use super::{ColourSpace, Depth, Embeddable, Payload, admit_geometry};
use crate::contracts::Error;

pub(crate) const MAX_DECODED_RASTER_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy)]
struct Pass {
    x: usize,
    y: usize,
    across: usize,
    down: usize,
}

impl Pass {
    const fn new(x: usize, y: usize, across: usize, down: usize) -> Self {
        Self { x, y, across, down }
    }
}

const WHOLE: [Pass; 1] = [Pass::new(0, 0, 1, 1)];

const ADAM7: [Pass; 7] = [
    Pass::new(0, 0, 8, 8),
    Pass::new(4, 0, 8, 8),
    Pass::new(0, 4, 4, 8),
    Pass::new(2, 0, 4, 4),
    Pass::new(0, 2, 2, 4),
    Pass::new(1, 0, 2, 2),
    Pass::new(0, 1, 1, 2),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Gray,
    Rgb,
    Palette,
    GrayAlpha,
    RgbAlpha,
}

impl Kind {
    const fn stored(self) -> u64 {
        match self {
            Self::Gray | Self::Palette => 1,
            Self::GrayAlpha => 2,
            Self::Rgb => 3,
            Self::RgbAlpha => 4,
        }
    }

    pub(super) const fn colour(self) -> ColourSpace {
        match self {
            Self::Gray | Self::GrayAlpha => ColourSpace::Gray,
            Self::Rgb | Self::Palette | Self::RgbAlpha => ColourSpace::Rgb,
        }
    }
}

pub(super) struct Source<'a> {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) kind: Kind,

    pub(super) bits: u8,

    pub(super) interlaced: bool,
    pub(super) idat: &'a [u8],
    pub(super) colouring: Colouring<'a>,
    pub(super) profile: bool,
}

#[derive(Default)]
pub(super) struct Colouring<'a> {
    pub(super) palette: Option<&'a [u8]>,
    pub(super) transparency: Option<&'a [u8]>,
}

impl<'a> Colouring<'a> {
    pub(super) fn palette(
        &mut self,
        kind: Option<Kind>,
        data: &'a [u8],
        idat: &[u8],
    ) -> Result<(), Error> {
        let allowed = match kind {
            Some(Kind::Rgb | Kind::Palette | Kind::RgbAlpha) => true,
            Some(Kind::Gray | Kind::GrayAlpha) | None => false,
        };
        if !allowed || self.palette.is_some() || self.transparency.is_some() || !idat.is_empty() {
            return Err(refuse("a PNG puts a palette where none may be"));
        }
        self.palette = Some(data);
        Ok(())
    }

    pub(super) fn transparency(
        &mut self,
        kind: Option<Kind>,
        data: &'a [u8],
        idat: &[u8],
    ) -> Result<(), Error> {
        let allowed = match kind {
            Some(Kind::Palette) => self.palette.is_some(),
            Some(Kind::Gray | Kind::Rgb | Kind::GrayAlpha | Kind::RgbAlpha) => true,
            None => false,
        };
        if !allowed || self.transparency.is_some() || !idat.is_empty() {
            return Err(refuse("a PNG puts a transparency chunk where none may be"));
        }
        self.transparency = Some(data);
        Ok(())
    }
}

const fn refuse(what: &'static str) -> Error {
    Error::ImageRefused { what }
}

enum Clear<'a> {
    Nothing,

    Colour(Vec<u16>),

    Entries(&'a [u8]),
}

pub(super) fn read(source: &Source<'_>) -> Result<Embeddable, Error> {
    let colour = source.kind.colour();
    let (width, height) = admit_geometry(source.width, source.height, colour)?;
    let palette = palette_of(source)?;
    let clear = transparency_of(source, palette.len())?;
    let out_depth = if source.bits == 16 {
        Depth::Sixteen
    } else {
        Depth::Eight
    };
    let wide: u64 = match out_depth {
        Depth::Eight => 1,
        Depth::Sixteen => 2,
    };
    let has_alpha =
        matches!(source.kind, Kind::GrayAlpha | Kind::RgbAlpha) || !matches!(clear, Clear::Nothing);
    let pixels = u64::from(source.width) * u64::from(source.height);
    let planes = u64::from(colour.components()) + u64::from(has_alpha);

    if pixels.saturating_mul(planes * wide) > MAX_DECODED_RASTER_BYTES {
        return Err(refuse(
            "a PNG that has to be decoded and is too large to decode within the memory ceiling",
        ));
    }
    let samples = Samples::unpack(source)?;

    let mut out = Planes {
        colour: Vec::new(),
        alpha: Vec::new(),
        opaque: true,
    };
    for row in samples.bytes.chunks_exact(samples.row_bytes) {
        for x in 0..samples.width {
            let mut pixel = [0_u16; 4];
            for (channel, value) in pixel.iter_mut().take(samples.stored).enumerate() {
                *value = samples.sample(row, x * samples.stored + channel);
            }
            out.push(source.kind, source.bits, out_depth, pixel, &palette, &clear)?;
        }
    }
    let alpha = (!out.opaque).then(|| compress(&out.alpha));
    Ok(Embeddable {
        width,
        height,
        colour,
        payload: Payload::Raster(out_depth),
        bytes: compress(&out.colour),
        alpha,
        profile_ignored: source.profile,
        animated: false,
        orientation: super::Orientation::Upright,
        orientation_unread: false,
        cmyk_converted: false,
    })
}

pub(super) fn admit_canvas(width: u32, height: u32) -> Result<usize, Error> {
    admit_geometry(width, height, ColourSpace::Rgb)?;
    let too_large = || refuse("a picture too large to decode within the memory ceiling");
    let bytes = u64::from(width) * u64::from(height) * 4;
    if bytes > MAX_DECODED_RASTER_BYTES {
        return Err(too_large());
    }
    usize::try_from(bytes).map_err(|_| too_large())
}

pub(super) fn from_rgba(
    width: u32,
    height: u32,
    pixels: &[u8],
    profile_ignored: bool,
    animated: bool,
) -> Result<Embeddable, Error> {
    if pixels.len() != admit_canvas(width, height)? {
        return Err(refuse(
            "a picture that does not decode to the size it declares",
        ));
    }
    let (width, height) = admit_geometry(width, height, ColourSpace::Rgb)?;
    let (pixels, _) = pixels.as_chunks::<4>();
    let colour: Vec<u8> = pixels
        .iter()
        .flat_map(|[red, green, blue, _]| [*red, *green, *blue])
        .collect();
    let alpha = pixels
        .iter()
        .any(|[.., alpha]| *alpha != 0xFF)
        .then(|| compress(&pixels.iter().map(|[.., alpha]| *alpha).collect::<Vec<_>>()));
    Ok(Embeddable {
        width,
        height,
        colour: ColourSpace::Rgb,
        payload: Payload::Raster(Depth::Eight),
        bytes: compress(&colour),
        alpha,
        profile_ignored,
        animated,
        orientation: super::Orientation::Upright,
        orientation_unread: false,
        cmyk_converted: false,
    })
}

fn palette_of(source: &Source<'_>) -> Result<Vec<[u8; 3]>, Error> {
    if source.kind != Kind::Palette {
        return Ok(Vec::new());
    }
    let bytes = source
        .colouring
        .palette
        .ok_or_else(|| refuse("a palette PNG without its palette"))?;
    let (colours, rest) = bytes.as_chunks::<3>();
    let most = 1_usize << source.bits.min(8);
    if colours.is_empty() || !rest.is_empty() || colours.len() > most {
        return Err(refuse("a PNG palette of the wrong size"));
    }
    Ok(colours.to_vec())
}

fn transparency_of<'a>(source: &Source<'a>, entries: usize) -> Result<Clear<'a>, Error> {
    let Some(bytes) = source.colouring.transparency else {
        return Ok(Clear::Nothing);
    };
    let wrong = || refuse("a PNG transparency chunk of the wrong size for its colour type");
    let colour = |count: usize| {
        let (values, rest) = bytes.as_chunks::<2>();
        if values.len() != count || !rest.is_empty() {
            return Err(wrong());
        }
        Ok(Clear::Colour(
            values
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect(),
        ))
    };
    match source.kind {
        Kind::Gray => colour(1),
        Kind::Rgb => colour(3),
        Kind::Palette if !bytes.is_empty() && bytes.len() <= entries => Ok(Clear::Entries(bytes)),
        Kind::Palette => Err(wrong()),
        Kind::GrayAlpha | Kind::RgbAlpha => Err(refuse(
            "a PNG with both an alpha channel and a transparency chunk",
        )),
    }
}

struct Samples {
    bytes: Vec<u8>,
    row_bytes: usize,
    width: usize,
    stored: usize,
    bits: u8,
}

impl Samples {
    fn unpack(source: &Source<'_>) -> Result<Self, Error> {
        let broken = || {
            refuse(
                "a PNG whose compressed data does not decode to the size its header declares, \
                 or whose rows do not carry a filter PNG defines",
            )
        };
        let overflow = || refuse("a PNG's declared size overflows its own row arithmetic");
        let width = usize::try_from(source.width).map_err(|_| overflow())?;
        let height = usize::try_from(source.height).map_err(|_| overflow())?;
        let stored = usize::try_from(source.kind.stored()).map_err(|_| overflow())?;
        let pixel_bits = stored * usize::from(source.bits);
        let row_of = |pixels: usize| {
            pixels
                .checked_mul(pixel_bits)
                .map(|bits| bits.div_ceil(8))
                .ok_or_else(overflow)
        };
        let row_bytes = row_of(width)?;
        let passes: &[Pass] = if source.interlaced { &ADAM7 } else { &WHOLE };

        let mut sweeps = Vec::new();
        let mut expected = 0_usize;
        for pass in passes {
            let across = width.saturating_sub(pass.x).div_ceil(pass.across);
            let down = height.saturating_sub(pass.y).div_ceil(pass.down);
            if across == 0 || down == 0 {
                continue;
            }
            let row = row_of(across)?;
            let length = (row + 1).checked_mul(down).ok_or_else(overflow)?;
            expected = expected.checked_add(length).ok_or_else(overflow)?;
            sweeps.push((*pass, across, row, length));
        }
        let filtered =
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(source.idat, expected)
                .map_err(|_| broken())?;
        if filtered.len() != expected {
            return Err(broken());
        }

        let stride = pixel_bits.div_ceil(8);
        let bytes = if source.interlaced {
            let mut whole = vec![0_u8; row_bytes.checked_mul(height).ok_or_else(overflow)?];
            let mut rest = filtered.as_slice();
            for (pass, across, row, length) in sweeps {
                let (mine, after) = rest.split_at_checked(length).ok_or_else(broken)?;
                rest = after;
                let sweep = unfilter(mine, row, stride).ok_or_else(broken)?;
                for (y, line) in sweep.chunks_exact(row).enumerate() {
                    let start = (pass.y + y * pass.down) * row_bytes;
                    let target = whole.get_mut(start..start + row_bytes).ok_or_else(broken)?;
                    for x in 0..across {
                        copy_pixel(line, x, target, pass.x + x * pass.across, pixel_bits);
                    }
                }
            }
            whole
        } else {
            unfilter(&filtered, row_bytes, stride).ok_or_else(broken)?
        };
        Ok(Self {
            bytes,
            row_bytes,
            width,
            stored,
            bits: source.bits,
        })
    }

    fn sample(&self, row: &[u8], index: usize) -> u16 {
        let byte = |at: usize| u16::from(row.get(at).copied().unwrap_or(0));
        match self.bits {
            16 => byte(index * 2) << 8 | byte(index * 2 + 1),
            8 => byte(index),
            bits => {
                let at = index * usize::from(bits);

                let shift = 8 - usize::from(bits) - at % 8;
                (byte(at / 8) >> shift) & ((1 << bits) - 1)
            }
        }
    }
}

fn unfilter(filtered: &[u8], row_bytes: usize, stride: usize) -> Option<Vec<u8>> {
    let mut bytes: Vec<u8> = Vec::with_capacity(filtered.len());
    for line in filtered.chunks_exact(row_bytes + 1) {
        let (filter, data) = line.split_first()?;
        let start = bytes.len();
        for (x, raw) in data.iter().enumerate() {
            let at = |index: Option<usize>| index.and_then(|i| bytes.get(i)).copied().unwrap_or(0);
            let here = start + x;
            let left = at((x >= stride).then(|| here - stride));
            let up = at(here.checked_sub(row_bytes));
            let corner = at((x >= stride)
                .then(|| here.checked_sub(row_bytes + stride))
                .flatten());
            let predicted = match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => left.midpoint(up),
                4 => paeth(left, up, corner),
                _ => return None,
            };
            bytes.push(raw.wrapping_add(predicted));
        }
    }
    Some(bytes)
}

fn copy_pixel(source: &[u8], from: usize, target: &mut [u8], to: usize, pixel_bits: usize) {
    if pixel_bits >= 8 {
        let size = pixel_bits / 8;
        if let (Some(source), Some(target)) = (
            source.get(from * size..(from + 1) * size),
            target.get_mut(to * size..(to + 1) * size),
        ) {
            target.copy_from_slice(source);
        }
        return;
    }
    let shift = |index: usize| 8 - pixel_bits - index * pixel_bits % 8;
    let Some(byte) = source.get(from * pixel_bits / 8) else {
        return;
    };
    let value = (byte >> shift(from)) & ((1 << pixel_bits) - 1);
    if let Some(byte) = target.get_mut(to * pixel_bits / 8) {
        *byte |= value << shift(to);
    }
}

fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let estimate = i16::from(left) + i16::from(up) - i16::from(corner);
    let distance = |value: u8| (estimate - i16::from(value)).abs();
    if distance(left) <= distance(up) && distance(left) <= distance(corner) {
        left
    } else if distance(up) <= distance(corner) {
        up
    } else {
        corner
    }
}

struct Planes {
    colour: Vec<u8>,
    alpha: Vec<u8>,

    opaque: bool,
}

impl Planes {
    fn push(
        &mut self,
        kind: Kind,
        bits: u8,
        wide: Depth,
        pixel: [u16; 4],
        palette: &[[u8; 3]],
        clear: &Clear<'_>,
    ) -> Result<(), Error> {
        let full = match wide {
            Depth::Eight => 0xFF,
            Depth::Sixteen => 0xFFFF,
        };

        let spread = |value: u16| match bits {
            1 => value * 0xFF,
            2 => value * 0x55,
            4 => value * 0x11,
            _ => value,
        };
        let keyed = |values: &[u16]| match clear {
            Clear::Colour(key) if key.as_slice() == values => Some(0),
            Clear::Colour(_) => Some(full),
            Clear::Nothing | Clear::Entries(_) => None,
        };
        let [first, second, third, fourth] = pixel;
        let alpha = match kind {
            Kind::Gray => {
                self.put(wide, spread(first));
                keyed(&[first])
            }
            Kind::Rgb => {
                for value in [first, second, third] {
                    self.put(wide, value);
                }
                keyed(&[first, second, third])
            }
            Kind::GrayAlpha => {
                self.put(wide, first);
                Some(second)
            }
            Kind::RgbAlpha => {
                for value in [first, second, third] {
                    self.put(wide, value);
                }
                Some(fourth)
            }
            Kind::Palette => {
                let index = usize::from(first);
                let colour = palette
                    .get(index)
                    .ok_or_else(|| refuse("a PNG pixel points past the end of its palette"))?;
                self.colour.extend_from_slice(colour);
                match clear {
                    Clear::Entries(entries) => {
                        Some(entries.get(index).map_or(full, |a| u16::from(*a)))
                    }
                    Clear::Nothing | Clear::Colour(_) => None,
                }
            }
        };
        if let Some(alpha) = alpha {
            self.opaque &= alpha == full;
            put(&mut self.alpha, wide, alpha);
        }
        Ok(())
    }

    fn put(&mut self, wide: Depth, value: u16) {
        put(&mut self.colour, wide, value);
    }
}

fn put(plane: &mut Vec<u8>, wide: Depth, value: u16) {
    let [high, low] = value.to_be_bytes();
    match wide {
        Depth::Eight => plane.push(low),
        Depth::Sixteen => plane.extend_from_slice(&[high, low]),
    }
}

pub(super) fn compress(plane: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(plane, 6)
}
