use crate::contracts::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColourSpace {
    Gray,

    Rgb,
}

impl ColourSpace {
    #[must_use]
    pub(crate) const fn components(self) -> u8 {
        match self {
            Self::Gray => 1,
            Self::Rgb => 3,
        }
    }
}

mod cmyk;
mod decode;
mod gif_file;
mod orientation;
mod webp_file;

pub(crate) use gif_file::read_gif;
use orientation::ExifTurn;
pub(crate) use orientation::Orientation;
pub(crate) use webp_file::read_webp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Depth {
    Eight,
    Sixteen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Payload {
    PngIdat(Depth),

    Raster(Depth),

    JpegFile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent fact the document is told once (animation, a dropped profile, a converted colour space, an unread EXIF block); they combine freely, so a state enum would merge facts that are not one state"
)]
pub(crate) struct Embeddable {
    width: u16,
    height: u16,
    colour: ColourSpace,
    payload: Payload,
    bytes: Vec<u8>,

    alpha: Option<Vec<u8>>,

    profile_ignored: bool,

    animated: bool,

    orientation: Orientation,

    orientation_unread: bool,

    cmyk_converted: bool,
}

pub(crate) const MAX_IMAGE_DIMENSION: u16 = 20_000;

pub(crate) const MAX_DECODED_SAMPLE_PRODUCT: u64 = 160_000_000;

impl Embeddable {
    #[must_use]
    pub(crate) const fn width(&self) -> u16 {
        self.width
    }

    #[must_use]
    pub(crate) const fn height(&self) -> u16 {
        self.height
    }

    #[must_use]
    pub(crate) const fn orientation(&self) -> Orientation {
        self.orientation
    }

    #[must_use]
    pub(crate) const fn shown_size(&self) -> (u16, u16) {
        if self.orientation.sideways() {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    #[must_use]
    pub(crate) const fn colour(&self) -> ColourSpace {
        self.colour
    }

    #[must_use]
    pub(crate) const fn payload(&self) -> Payload {
        self.payload
    }

    #[must_use]
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn admit(
        width: u32,
        height: u32,
        colour: ColourSpace,
        payload: Payload,
        bytes: Vec<u8>,
        profile_ignored: bool,
    ) -> Result<Self, Error> {
        let (width, height) = admit_geometry(width, height, colour)?;
        Ok(Self {
            width,
            height,
            colour,
            payload,
            bytes,
            alpha: None,
            profile_ignored,
            animated: false,
            orientation: Orientation::Upright,
            orientation_unread: false,
            cmyk_converted: false,
        })
    }

    #[must_use]
    pub(crate) fn alpha(&self) -> Option<&[u8]> {
        self.alpha.as_deref()
    }

    #[must_use]
    pub(crate) const fn profile_ignored(&self) -> bool {
        self.profile_ignored
    }

    #[must_use]
    pub(crate) const fn cmyk_converted(&self) -> bool {
        self.cmyk_converted
    }

    #[must_use]
    pub(crate) const fn orientation_unread(&self) -> bool {
        self.orientation_unread
    }

    #[must_use]
    fn turned(mut self, turn: ExifTurn) -> Self {
        match turn {
            ExifTurn::Stated(orientation) => self.orientation = orientation,
            ExifTurn::NotStated => {}
            ExifTurn::Unreadable => self.orientation_unread = true,
        }
        self
    }

    #[must_use]
    pub(crate) const fn animated(&self) -> bool {
        self.animated
    }
}

fn admit_geometry(width: u32, height: u32, colour: ColourSpace) -> Result<(u16, u16), Error> {
    {
        if width == 0 || height == 0 {
            return Err(Error::ImageRefused {
                what: "an image declares a zero dimension",
            });
        }

        let admit = |value: u32| {
            u16::try_from(value)
                .ok()
                .filter(|small| *small <= MAX_IMAGE_DIMENSION)
                .ok_or(Error::ImageRefused {
                    what: "an image declares a dimension above the ceiling",
                })
        };
        let (width_small, height_small) = (admit(width)?, admit(height)?);
        let samples = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|area| area.checked_mul(u64::from(colour.components())));
        match samples {
            Some(total) if total <= MAX_DECODED_SAMPLE_PRODUCT => {}
            _ => {
                return Err(Error::ImageRefused {
                    what: "an image declares more samples than the ceiling allows",
                });
            }
        }
        Ok((width_small, height_small))
    }
}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

pub(crate) fn read_png(bytes: &[u8]) -> Result<Embeddable, Error> {
    let chunks = walk_png_chunks(bytes)?;
    let turn = chunks.exif;
    picture_of_png(chunks).map(|picture| picture.turned(turn))
}

fn picture_of_png(chunks: PngChunks<'_>) -> Result<Embeddable, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    let PngChunks {
        width,
        height,
        kind,
        bits,
        interlaced,
        idat,
        colouring,
        profile,
        ..
    } = chunks;

    let depth = match (kind, bits, colouring.transparency) {
        (decode::Kind::Gray | decode::Kind::Rgb, 8, None) if !interlaced => Depth::Eight,
        (decode::Kind::Gray | decode::Kind::Rgb, 16, None) if !interlaced => Depth::Sixteen,
        _ => {
            return decode::read(&decode::Source {
                width,
                height,
                kind,
                bits,
                interlaced,
                idat: &idat,
                colouring,
                profile,
            });
        }
    };
    let colour = kind.colour();

    admit_geometry(width, height, colour)?;

    let sample_bytes = match depth {
        Depth::Eight => 1,
        Depth::Sixteen => 2,
    };
    let row = u64::from(width)
        .checked_mul(u64::from(colour.components()) * sample_bytes)
        .and_then(|row| row.checked_add(1))
        .ok_or_else(|| refuse("a PNG's declared size overflows its own row arithmetic"))?;
    let expected = row
        .checked_mul(u64::from(height))
        .ok_or_else(|| refuse("a PNG's declared size overflows its own row arithmetic"))?;
    if !inflates_to_exactly(&idat, expected, row) {
        return Err(refuse(
            "a PNG whose compressed data does not decode to the size its header declares, \
             or whose rows do not carry the filter bytes a predictor needs",
        ));
    }

    Embeddable::admit(
        width,
        height,
        colour,
        Payload::PngIdat(depth),
        idat,
        profile,
    )
}

#[derive(Clone, Copy)]
struct Header {
    width: u32,
    height: u32,
    kind: decode::Kind,
    bits: u8,
    interlaced: bool,
}

struct PngChunks<'a> {
    width: u32,
    height: u32,
    kind: decode::Kind,
    bits: u8,
    interlaced: bool,
    idat: Vec<u8>,
    colouring: decode::Colouring<'a>,
    profile: bool,

    exif: ExifTurn,
}

fn read_png_chunk(bytes: &[u8], at: usize) -> Result<([u8; 4], &[u8], usize), Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    let declared = u32::from_be_bytes(
        bytes
            .get(at..at + 4)
            .and_then(|slice| slice.try_into().ok())
            .ok_or_else(|| refuse("a PNG chunk header runs past the end of the file"))?,
    );
    let length = usize::try_from(declared)
        .map_err(|_| refuse("a PNG chunk length does not fit this machine's addressing"))?;
    let tag: [u8; 4] = bytes
        .get(at + 4..at + 8)
        .and_then(|slice| slice.try_into().ok())
        .ok_or_else(|| refuse("a PNG chunk header runs past the end of the file"))?;
    let data = bytes
        .get(at + 8..at + 8 + length)
        .ok_or_else(|| refuse("a PNG chunk claims more data than the file holds"))?;
    let stated = u32::from_be_bytes(
        bytes
            .get(at + 8 + length..at + 12 + length)
            .and_then(|slice| slice.try_into().ok())
            .ok_or_else(|| refuse("a PNG chunk is missing its checksum"))?,
    );
    if crc32(tag, data) != stated {
        return Err(refuse("a PNG chunk fails its own checksum"));
    }
    Ok((tag, data, at + 12 + length))
}

fn walk_png_chunks(bytes: &[u8]) -> Result<PngChunks<'_>, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    if bytes.get(..PNG_SIGNATURE.len()) != Some(&PNG_SIGNATURE[..]) {
        return Err(refuse("a PNG does not begin with the PNG signature"));
    }

    let mut at = PNG_SIGNATURE.len();
    let mut header: Option<Header> = None;
    let mut colouring = decode::Colouring::default();
    let mut idat: Vec<u8> = Vec::new();
    let mut ended = false;
    let mut idat_closed = false;
    let mut profile = false;
    let mut exif: Option<ExifTurn> = None;

    while at < bytes.len() {
        let (tag, data, next) = read_png_chunk(bytes, at)?;
        at = next;

        match &tag {
            b"IHDR" => {
                if header.is_some() {
                    return Err(refuse("a PNG carries more than one header chunk"));
                }
                header = Some(read_ihdr(data)?);
            }
            b"IDAT" => {
                if header.is_none() {
                    return Err(refuse("a PNG puts image data before its header"));
                }
                if idat_closed {
                    return Err(refuse("a PNG splits its image data around another chunk"));
                }
                idat.extend_from_slice(data);
            }
            b"IEND" => {
                ended = true;
                break;
            }
            b"PLTE" => colouring.palette(header.map(|header| header.kind), data, &idat)?,
            b"tRNS" => colouring.transparency(header.map(|header| header.kind), data, &idat)?,
            b"iCCP" => {
                profile = true;
            }
            b"eXIf" => {
                if !idat.is_empty() {
                    idat_closed = true;
                }

                exif = Some(match exif {
                    None => orientation::from_chunk(data),
                    Some(_) => ExifTurn::Unreadable,
                });
            }
            other => {
                if !idat.is_empty() {
                    idat_closed = true;
                }

                if other[0].is_ascii_uppercase() {
                    return Err(refuse(
                        "a PNG carries a critical chunk this version cannot read",
                    ));
                }
            }
        }
    }

    if !ended {
        return Err(refuse("a PNG has no end marker"));
    }
    let Header {
        width,
        height,
        kind,
        bits,
        interlaced,
    } = header.ok_or_else(|| refuse("a PNG has no header chunk"))?;
    if idat.is_empty() {
        return Err(refuse("a PNG carries no image data"));
    }

    Ok(PngChunks {
        width,
        height,
        kind,
        bits,
        interlaced,
        idat,
        colouring,
        profile,
        exif: exif.unwrap_or(ExifTurn::NotStated),
    })
}

fn check_rgb_transform(frame: &Frame, adobe: AdobeMarks) -> Result<(), Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    if frame.labelled_rgb && adobe.transform.is_none() {
        return Err(refuse(
            "a JPEG whose components are labelled RGB rather than YCbCr: its channels \
             would be drawn in the wrong order",
        ));
    }
    match adobe.transform {
        None | Some(1) => Ok(()),
        Some(_) => Err(refuse(
            "a JPEG whose Adobe colour transform is not YCbCr: its channels would be drawn \
             in the wrong order",
        )),
    }
}

pub(crate) fn read_jpeg(bytes: &[u8]) -> Result<Embeddable, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    if bytes.get(..2) != Some(&[0xFF, 0xD8][..]) {
        return Err(refuse(
            "a JPEG that does not begin with a start-of-image marker",
        ));
    }

    let mut at = 2_usize;
    let mut frame: Option<Frame> = None;
    let mut adobe = AdobeMarks::default();
    let mut icc = false;
    let mut scans = 0_usize;

    let mut first_scan_components = 0_usize;
    let mut exif: Option<ExifTurn> = None;
    let mut ended = false;
    let mut scanned = false;

    let mut irregular_header = false;

    while let Some(marker) = next_marker(bytes, &mut at, scanned, &mut irregular_header)? {
        match marker {
            0xC0..=0xC2 => {
                if frame.is_some() {
                    return Err(refuse("a JPEG carries more than one frame header"));
                }
                frame = Some(read_sof(marker == 0xC2, segment(bytes, &mut at)?)?);
            }

            0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF => {
                return Err(refuse(
                    "a JPEG that is lossless, hierarchical or arithmetic coded: those \
                     are not embedded",
                ));
            }

            0xE1 => {
                let data = segment(bytes, &mut at)?;
                if exif.is_none() {
                    exif = orientation::from_app1(data);
                }
            }

            0xEE => {
                let data = segment(bytes, &mut at)?;
                if data.starts_with(b"Adobe") {
                    adobe.record(data, scanned);
                }
            }

            0xE2 => {
                let data = segment(bytes, &mut at)?;
                if data.starts_with(b"ICC_PROFILE\0") {
                    icc = true;
                }
            }

            0xDA => {
                let data = segment(bytes, &mut at)?;
                if scans == 0 {
                    first_scan_components = usize::from(data.first().copied().unwrap_or(0));
                }
                scanned = true;
                scans = scans.saturating_add(1);
                skip_entropy(bytes, &mut at);
            }
            0xD9 => {
                ended = true;
                break;
            }
            _ => {
                let _ = segment(bytes, &mut at)?;
            }
        }
    }

    if !ended {
        return Err(refuse("a JPEG with no end-of-image marker"));
    }

    if !scanned {
        return Err(refuse(
            "a JPEG with no scan: its frame header describes nothing",
        ));
    }
    let frame = frame.ok_or_else(|| refuse("a JPEG with no frame header"))?;

    if frame.colour == FrameColour::Rgb {
        check_rgb_transform(&frame, adobe)?;
    }

    let image = match frame.colour {
        FrameColour::Gray => passthrough(&frame, ColourSpace::Gray, bytes)?,
        FrameColour::Rgb => passthrough(&frame, ColourSpace::Rgb, bytes)?,
        FrameColour::Cmyk => cmyk::admit(
            bytes,
            &frame,
            adobe,
            icc,
            scans,
            first_scan_components,
            irregular_header,
        )?,
    };
    Ok(image.turned(exif.unwrap_or(ExifTurn::NotStated)))
}

fn passthrough(frame: &Frame, space: ColourSpace, bytes: &[u8]) -> Result<Embeddable, Error> {
    Embeddable::admit(
        frame.width,
        frame.height,
        space,
        Payload::JpegFile,
        bytes.to_vec(),
        false,
    )
}

fn next_marker(
    bytes: &[u8],
    at: &mut usize,
    scanned: bool,
    irregular: &mut bool,
) -> Result<Option<u8>, Error> {
    while let Some(byte) = bytes.get(*at) {
        if *byte != 0xFF {
            return Err(Error::ImageRefused {
                what: "a JPEG segment does not start where the previous one ended",
            });
        }

        let mut code = *at + 1;
        while bytes.get(code) == Some(&0xFF) {
            code += 1;
        }
        let Some(found) = bytes.get(code).copied() else {
            return Ok(None);
        };
        *at = code + 1;
        if !scanned && (found == 0x00 || found == 0x01 || (0xD0..=0xD7).contains(&found)) {
            *irregular = true;
        }

        if (0xD0..=0xD7).contains(&found) || found == 0x01 {
            continue;
        }
        return Ok(Some(found));
    }
    Ok(None)
}

fn segment<'a>(bytes: &'a [u8], at: &mut usize) -> Result<&'a [u8], Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    let length = usize::from(u16::from_be_bytes(
        bytes
            .get(*at..*at + 2)
            .and_then(|slice| slice.try_into().ok())
            .ok_or_else(|| refuse("a JPEG segment header runs past the end of the file"))?,
    ));

    let payload = length
        .checked_sub(2)
        .ok_or_else(|| refuse("a JPEG segment declares a length below its own header"))?;
    let data = bytes
        .get(*at + 2..*at + 2 + payload)
        .ok_or_else(|| refuse("a JPEG segment claims more data than the file holds"))?;
    *at += 2 + payload;
    Ok(data)
}

fn skip_entropy(bytes: &[u8], at: &mut usize) {
    while let Some(byte) = bytes.get(*at) {
        if *byte != 0xFF {
            *at += 1;
            continue;
        }
        match bytes.get(*at + 1) {
            Some(0x00) => *at += 2,
            Some(next) if (0xD0..=0xD7).contains(next) => *at += 2,
            Some(_) => return,
            None => {
                *at += 1;
                return;
            }
        }
    }
}

struct Frame {
    width: u32,
    height: u32,
    colour: FrameColour,

    progressive: bool,

    labelled_rgb: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameColour {
    Gray,
    Rgb,
    Cmyk,
}

const ADOBE_TRANSFORM_AT: usize = 11;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct AdobeMarks {
    count: usize,

    late: bool,

    transform: Option<u8>,

    short: bool,
}

impl AdobeMarks {
    fn record(&mut self, data: &[u8], after_scan: bool) {
        self.count = self.count.saturating_add(1);
        self.late |= after_scan;
        self.short = data.len() <= ADOBE_TRANSFORM_AT;
        self.transform = data.get(ADOBE_TRANSFORM_AT).or(data.last()).copied();
    }
}

fn read_sof(progressive: bool, data: &[u8]) -> Result<Frame, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    let byte = |at: usize| -> Result<u8, Error> {
        data.get(at)
            .copied()
            .ok_or_else(|| refuse("a JPEG frame header is too short"))
    };
    let field = |at: usize| -> Result<u32, Error> {
        Ok(u32::from(u16::from_be_bytes(
            data.get(at..at + 2)
                .and_then(|slice| slice.try_into().ok())
                .ok_or_else(|| refuse("a JPEG frame header is too short"))?,
        )))
    };
    if byte(0)? != 8 {
        return Err(refuse("a JPEG that is not 8 bits per component"));
    }
    let height = field(1)?;
    let width = field(3)?;
    let colour = match byte(5)? {
        1 => FrameColour::Gray,
        3 => FrameColour::Rgb,
        4 => FrameColour::Cmyk,
        _ => {
            return Err(refuse(
                "a JPEG with a component count this version cannot describe",
            ));
        }
    };

    let labelled_rgb = colour == FrameColour::Rgb
        && b"RGB"
            .iter()
            .enumerate()
            .all(|(index, wanted)| byte(6 + index * 3).is_ok_and(|found| found == *wanted));
    Ok(Frame {
        width,
        height,
        colour,
        progressive,
        labelled_rgb,
    })
}

fn read_ihdr(data: &[u8]) -> Result<Header, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    let field = |at: usize| -> Result<u32, Error> {
        Ok(u32::from_be_bytes(
            data.get(at..at + 4)
                .and_then(|slice| slice.try_into().ok())
                .ok_or_else(|| refuse("a PNG header chunk is the wrong size"))?,
        ))
    };
    if data.len() != 13 {
        return Err(refuse("a PNG header chunk is the wrong size"));
    }
    let width = field(0)?;
    let height = field(4)?;
    let byte = |at: usize| -> Result<u8, Error> {
        data.get(at)
            .copied()
            .ok_or_else(|| refuse("a PNG header chunk is the wrong size"))
    };
    let interlaced = match byte(12)? {
        0 => false,
        1 => true,
        _ => return Err(refuse("a PNG with an interlace method PNG does not define")),
    };

    if byte(10)? != 0 {
        return Err(refuse(
            "a PNG declaring a compression method that is not deflate",
        ));
    }
    if byte(11)? != 0 {
        return Err(refuse(
            "a PNG declaring a filter method PDF's predictor does not implement",
        ));
    }
    let kind = match byte(9)? {
        0 => decode::Kind::Gray,
        2 => decode::Kind::Rgb,
        3 => decode::Kind::Palette,
        4 => decode::Kind::GrayAlpha,
        6 => decode::Kind::RgbAlpha,
        _ => return Err(refuse("a PNG with an unknown colour type")),
    };
    let bits = byte(8)?;
    let defined = match kind {
        decode::Kind::Gray => matches!(bits, 1 | 2 | 4 | 8 | 16),
        decode::Kind::Palette => matches!(bits, 1 | 2 | 4 | 8),
        decode::Kind::Rgb | decode::Kind::GrayAlpha | decode::Kind::RgbAlpha => {
            matches!(bits, 8 | 16)
        }
    };
    if !defined {
        return Err(refuse(
            "a PNG with a bit depth its colour type does not allow",
        ));
    }
    Ok(Header {
        width,
        height,
        kind,
        bits,
        interlaced,
    })
}

fn inflates_to_exactly(zlib: &[u8], expected: u64, row: u64) -> bool {
    use miniz_oxide::inflate::TINFLStatus;
    use miniz_oxide::inflate::core::{
        DecompressorOxide, decompress,
        inflate_flags::{TINFL_FLAG_HAS_MORE_INPUT, TINFL_FLAG_PARSE_ZLIB_HEADER},
    };

    let mut state = DecompressorOxide::new();

    let mut window = vec![0_u8; 32 * 1024];
    let mut read = 0_usize;
    let mut written = 0_u64;

    loop {
        let Some(rest) = zlib.get(read..) else {
            return false;
        };

        let flags = TINFL_FLAG_PARSE_ZLIB_HEADER | TINFL_FLAG_HAS_MORE_INPUT;

        let before = written;
        let (status, consumed, produced) = decompress(&mut state, rest, &mut window, 0, flags);
        read = read.saturating_add(consumed);
        written = match u64::try_from(produced).map(|out| written.saturating_add(out)) {
            Ok(total) => total,
            Err(_) => return false,
        };

        if written > expected {
            return false;
        }

        if !row_heads_are_filters(&window, before, produced, row) {
            return false;
        }
        match status {
            TINFLStatus::Done => return written == expected,
            TINFLStatus::HasMoreOutput | TINFLStatus::NeedsMoreInput => {
                if consumed == 0 && produced == 0 {
                    return false;
                }
            }
            TINFLStatus::FailedCannotMakeProgress
            | TINFLStatus::BadParam
            | TINFLStatus::Adler32Mismatch
            | TINFLStatus::Failed => return false,
        }
    }
}

fn row_heads_are_filters(window: &[u8], before: u64, produced: usize, row: u64) -> bool {
    if row == 0 {
        return false;
    }
    let Ok(produced) = u64::try_from(produced) else {
        return false;
    };

    let offset = before % row;
    let mut at = if offset == 0 {
        before
    } else {
        before.saturating_add(row - offset)
    };
    while at < before.saturating_add(produced) {
        let Ok(index) = usize::try_from(at - before) else {
            return false;
        };
        match window.get(index) {
            Some(0..=4) => {}
            _ => return false,
        }
        at = at.saturating_add(row);
    }
    true
}

fn crc32(tag: [u8; 4], data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for byte in tag.iter().chain(data.iter()) {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = 0_u32.wrapping_sub(crc & 1);
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}
