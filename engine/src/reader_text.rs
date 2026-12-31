use read_fonts::TableProvider;
use unicode_script::{Script, UnicodeScript as _};

use crate::contracts::FallbackStyle;
use crate::encoding;
use crate::metrics::Face;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Lane {
    Base,

    Chinese,

    Japanese,

    Korean,

    Other,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Segment<'a> {
    pub(crate) lane: Lane,
    pub(crate) text: &'a str,
}

pub(crate) const FULL_WIDTH: u16 = 1_000;

const HALF_WIDTH: u16 = 500;

#[must_use]
pub(crate) fn lane_of(character: char) -> Lane {
    if encoding::is_representable(character) {
        return Lane::Base;
    }
    match character {
        '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' => Lane::Japanese,
        '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7a3}' => Lane::Korean,
        '\u{2e80}'..='\u{303f}'
        | '\u{3100}'..='\u{312f}'
        | '\u{3190}'..='\u{31ef}'
        | '\u{3200}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{fe30}'..='\u{fe4f}'
        | '\u{ff01}'..='\u{ff60}'
        | '\u{ffe0}'..='\u{ffe6}' => Lane::Chinese,
        _ => Lane::Other,
    }
}

#[must_use]
pub(crate) fn segments(text: &str) -> Vec<Segment<'_>> {
    let japanese = text.chars().any(|c| lane_of(c) == Lane::Japanese);
    let resolve = |character| match lane_of(character) {
        Lane::Chinese if japanese => Lane::Japanese,
        lane @ (Lane::Base | Lane::Chinese | Lane::Japanese | Lane::Korean | Lane::Other) => lane,
    };
    let mut found = Vec::new();
    let mut start = 0;
    let mut current = None;
    for (offset, character) in text.char_indices() {
        let lane = resolve(character);
        if let Some(previous) = current
            && previous != lane
        {
            if let Some(piece) = text.get(start..offset) {
                found.push(Segment {
                    lane: previous,
                    text: piece,
                });
            }
            start = offset;
        }
        current = Some(lane);
    }
    if let (Some(lane), Some(piece)) = (current, text.get(start..)) {
        found.push(Segment { lane, text: piece });
    }
    found
}

#[must_use]
pub(crate) const fn fallback_source(style: FallbackStyle) -> &'static [u8] {
    match style {
        FallbackStyle::Regular => include_bytes!("../data/LiberationSans-Regular.ttf"),
        FallbackStyle::Bold => include_bytes!("../data/LiberationSans-Bold.ttf"),
        FallbackStyle::Italic => include_bytes!("../data/LiberationSans-Italic.ttf"),
        FallbackStyle::BoldItalic => include_bytes!("../data/LiberationSans-BoldItalic.ttf"),
    }
}

#[must_use]
pub(crate) fn fallback_glyph(style: FallbackStyle, character: char) -> Option<(u16, f32)> {
    if !matches!(
        character.script(),
        Script::Latin | Script::Greek | Script::Cyrillic
    ) || !character.is_alphabetic()
        || matches!(character, '\u{483}'..='\u{489}' | '\u{1dc0}'..='\u{1dff}')
    {
        return None;
    }
    let font = harfrust::FontRef::new(fallback_source(style)).ok()?;
    let glyph = font.cmap().ok()?.map_codepoint(character)?;
    let id = u16::try_from(glyph.to_u32()).ok()?;
    let advance = font.hmtx().ok()?.advance(glyph)?;
    let units = font.head().ok()?.units_per_em();
    (id != 0 && advance != 0 && units != 0)
        .then(|| (id, f32::from(advance) * 1_000.0 / f32::from(units)))
}

#[must_use]
pub(crate) fn other_width(style: FallbackStyle, character: char) -> f32 {
    if let Some((_, width)) = fallback_glyph(style, character) {
        return width;
    }
    if is_zero_width(character) {
        0.0
    } else if matches!(
        character,
        '\u{2600}'..='\u{27bf}' | '\u{1f300}'..='\u{1faff}' | '\u{20000}'..='\u{3fffd}'
    ) {
        f32::from(FULL_WIDTH)
    } else {
        f32::from(HALF_WIDTH)
    }
}

#[must_use]
pub(crate) fn is_zero_width(character: char) -> bool {
    character.is_control()
        || character.script() == Script::Inherited
        || matches!(
            character,
            '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
                | '\u{0900}'..='\u{0902}'
                | '\u{0941}'..='\u{0948}'
                | '\u{094d}'
                | '\u{0e31}'
                | '\u{0e34}'..='\u{0e3a}'
                | '\u{0e47}'..='\u{0e4e}'
        )
}

#[must_use]
pub(crate) fn measure(face: Face, text: &str, size: f32) -> f32 {
    segments(text)
        .iter()
        .map(|segment| match segment.lane {
            Lane::Base => face.measure(&encoding::to_winansi(segment.text), size),
            Lane::Chinese | Lane::Japanese | Lane::Korean => segment
                .text
                .chars()
                .map(|_| f32::from(FULL_WIDTH) * size / 1_000.0)
                .sum(),
            Lane::Other => segment
                .text
                .chars()
                .map(|c| other_width(face.into(), c) * size / 1_000.0)
                .sum(),
        })
        .sum()
}
