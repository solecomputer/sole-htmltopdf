use super::MAX_FACE_BYTES;
use crate::contracts::{FontStyle, FontWeight};
use read_fonts::TableProvider;
use std::collections::BTreeMap;

const MAX_MEMBERS: u32 = 64;

const MAX_TABLES: u16 = 256;

const MAX_EXPANDED_POINTS: u64 = 2_000_000;

const INSTANCED: [[u8; 4]; 6] = [*b"glyf", *b"head", *b"hhea", *b"hmtx", *b"loca", *b"maxp"];

const GIVEN: [[u8; 4]; 12] = [
    *b"HVAR", *b"MVAR", *b"avar", *b"cvar", *b"fvar", *b"glyf", *b"gvar", *b"head", *b"hhea",
    *b"hmtx", *b"loca", *b"maxp",
];

const VARIATION: [[u8; 4]; 8] = [
    *b"HVAR", *b"MVAR", *b"STAT", *b"VVAR", *b"avar", *b"cvar", *b"fvar", *b"gvar",
];

const HINTING: [[u8; 4]; 3] = [*b"cvt ", *b"fpgm", *b"prep"];

type Tables<'a> = BTreeMap<[u8; 4], &'a [u8]>;

struct Position {
    axes: Vec<(subsetter::Tag, f32)>,

    moved: bool,
}

#[must_use]
pub(crate) fn subset(face: &[u8], mapper: &subsetter::GlyphRemapper) -> Option<Vec<u8>> {
    std::panic::catch_unwind(|| subsetter::subset(face, 0, mapper).ok())
        .ok()
        .flatten()
}

#[must_use = "the face or the reason it cannot be used"]
pub(super) fn standalone(
    bytes: Vec<u8>,
    weight: FontWeight,
    style: FontStyle,
) -> Result<Vec<u8>, &'static str> {
    let flat = if bytes.starts_with(b"ttcf") {
        assemble(&member(&bytes, weight, style)?)?
    } else {
        bytes
    };
    match directory(&flat, 0) {
        Ok(tables) if tables.contains_key(b"fvar") => instance(&flat, &tables, weight, style),

        Ok(_) | Err(_) => Ok(flat),
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let field = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes(field.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(field.try_into().ok()?))
}

fn directory(file: &[u8], base: usize) -> Result<Tables<'_>, &'static str> {
    let damaged = "a damaged font table directory";
    let count = base
        .checked_add(4)
        .and_then(|at| u16_at(file, at))
        .ok_or(damaged)?;
    if count > MAX_TABLES {
        return Err("a font with too many tables");
    }
    let mut tables = Tables::new();

    let mut total = 0_usize;
    for index in 0..usize::from(count) {
        let record = base
            .checked_add(12)
            .and_then(|at| at.checked_add(index.checked_mul(16)?))
            .ok_or(damaged)?;
        let field = |offset: usize| {
            record
                .checked_add(offset)
                .and_then(|at| u32_at(file, at))
                .ok_or(damaged)
        };
        let tag = field(0)?.to_be_bytes();
        let start = usize::try_from(field(8)?).map_err(|_| damaged)?;
        let length = usize::try_from(field(12)?).map_err(|_| damaged)?;
        let data = start
            .checked_add(length)
            .and_then(|end| file.get(start..end))
            .ok_or(damaged)?;
        total = total.saturating_add(length);
        if total > MAX_FACE_BYTES {
            return Err("a font face larger than the byte limit");
        }
        tables.insert(tag, data);
    }
    Ok(tables)
}

fn member(file: &[u8], weight: FontWeight, style: FontStyle) -> Result<Tables<'_>, &'static str> {
    let unreadable = "a font collection with no readable member";
    let count = u32_at(file, 8).ok_or(unreadable)?;
    if count > MAX_MEMBERS {
        return Err("a font collection with too many members");
    }
    let mut best: Option<(u32, Tables<'_>)> = None;
    for index in 0..usize::try_from(count).map_err(|_| unreadable)? {
        let Some(tables) = index
            .checked_mul(4)
            .and_then(|at| at.checked_add(12))
            .and_then(|at| u32_at(file, at))
            .and_then(|base| usize::try_from(base).ok())
            .and_then(|base| directory(file, base).ok())
        else {
            continue;
        };
        let distance = distance(&tables, weight, style);
        if best.as_ref().is_none_or(|(nearest, _)| distance < *nearest) {
            best = Some((distance, tables));
        }
    }
    best.map(|(_, tables)| tables).ok_or(unreadable)
}

fn distance(tables: &Tables<'_>, weight: FontWeight, style: FontStyle) -> u32 {
    let os2 = tables.get(b"OS/2").copied().unwrap_or_default();
    let (Some(class), Some(selection)) = (u16_at(os2, 4), u16_at(os2, 62)) else {
        return u32::MAX;
    };
    let italic = selection & 1 != 0;
    let style_miss = if italic == (style == FontStyle::Italic) {
        0
    } else {
        10_000
    };
    let wanted: u16 = match weight {
        FontWeight::Normal => 400,
        FontWeight::Bold => 700,
    };
    u32::from(class.abs_diff(wanted)).saturating_add(style_miss)
}

fn assemble(tables: &Tables<'_>) -> Result<Vec<u8>, &'static str> {
    let large = "a font face larger than the byte limit";
    let count = u16::try_from(tables.len()).map_err(|_| large)?;
    let selector = u16::try_from(count.max(1).ilog2()).map_err(|_| large)?;
    let range = 1_u16
        .checked_shl(u32::from(selector))
        .and_then(|power| power.checked_mul(16))
        .ok_or(large)?;
    let shift = count.saturating_mul(16).saturating_sub(range);
    let mut head = Vec::new();
    head.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    for field in [count, range, selector, shift] {
        head.extend_from_slice(&field.to_be_bytes());
    }
    let start = usize::from(count).saturating_mul(16).saturating_add(12);
    let mut body = Vec::new();
    for (tag, data) in tables {
        let offset = u32::try_from(start.saturating_add(body.len())).map_err(|_| large)?;
        let length = u32::try_from(data.len()).map_err(|_| large)?;
        let checksum = data.chunks(4).fold(0_u32, |sum, chunk| {
            let mut word = [0_u8; 4];
            for (to, from) in word.iter_mut().zip(chunk) {
                *to = *from;
            }
            sum.wrapping_add(u32::from_be_bytes(word))
        });
        head.extend_from_slice(tag);
        for field in [checksum, offset, length] {
            head.extend_from_slice(&field.to_be_bytes());
        }
        body.extend_from_slice(data);
        body.resize(body.len().next_multiple_of(4), 0);
        if body.len() > MAX_FACE_BYTES {
            return Err(large);
        }
    }
    head.extend_from_slice(&body);
    if head.len() > MAX_FACE_BYTES {
        return Err(large);
    }
    Ok(head)
}

fn coordinates(
    font: &read_fonts::FontRef<'_>,
    weight: FontWeight,
    style: FontStyle,
) -> Result<Position, &'static str> {
    let damaged = "a damaged variable font";
    let axes = font
        .fvar()
        .and_then(|fvar| fvar.axes())
        .map_err(|_| damaged)?;
    let italic = style == FontStyle::Italic;
    let has_ital = axes.iter().any(|axis| axis.axis_tag() == *b"ital");
    let mut chosen = Vec::new();
    let mut moved = false;
    for axis in axes {
        let (low, default, high) = (
            axis.min_value().to_f32(),
            axis.default_value().to_f32(),
            axis.max_value().to_f32(),
        );
        if !(low <= default && default <= high) {
            return Err(damaged);
        }
        let tag = axis.axis_tag().to_be_bytes();
        let value = match &tag {
            b"wght" => match weight {
                FontWeight::Normal => 400.0_f32,
                FontWeight::Bold => 700.0,
            }
            .clamp(low, high),
            b"ital" if italic => 1.0_f32.clamp(low, high),
            b"slnt" if italic && !has_ital => low,
            _ => default,
        };
        moved |= value.to_bits() != default.to_bits();
        chosen.push((subsetter::Tag::new(&tag), value));
    }
    Ok(Position {
        axes: chosen,
        moved,
    })
}

fn instance(
    flat: &[u8],
    tables: &Tables<'_>,
    weight: FontWeight,
    style: FontStyle,
) -> Result<Vec<u8>, &'static str> {
    let failed = "a variable font that could not be set to the asked weight";
    if !tables.contains_key(b"glyf") {
        return Err("variable fonts without TrueType outlines are unsupported");
    }
    let font = read_fonts::FontRef::new(flat).map_err(|_| failed)?;
    let position = coordinates(&font, weight, style)?;
    let mut kept: Tables<'_> = tables
        .iter()
        .filter(|(tag, _)| !VARIATION.contains(tag))
        .map(|(tag, data)| (*tag, *data))
        .collect();

    if !position.moved {
        return assemble(&kept);
    }
    if !crate::outlines::expands_within(flat, MAX_EXPANDED_POINTS) {
        return Err("a variable font whose outlines are too large or damaged");
    }
    let given = assemble(
        &tables
            .iter()
            .filter(|(tag, _)| GIVEN.contains(tag))
            .map(|(tag, data)| (*tag, *data))
            .collect(),
    )?;
    let count = font.maxp().map_err(|_| failed)?.num_glyphs();
    let every: Vec<u16> = (0..count).collect();
    let mapper = subsetter::GlyphRemapper::new_from_glyphs_sorted(&every);

    let made = std::panic::catch_unwind(|| {
        subsetter::subset_with_variations(&given, 0, &position.axes, &mapper).ok()
    })
    .ok()
    .flatten()
    .ok_or(failed)?;
    let made = directory(&made, 0)?;
    for tag in INSTANCED {
        kept.insert(tag, made.get(&tag).copied().ok_or(failed)?);
    }
    for tag in HINTING {
        kept.remove(&tag);
    }
    assemble(&kept)
}
