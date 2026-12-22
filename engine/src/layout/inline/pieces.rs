use super::contracts::{Piece, Run, Token};
use crate::contracts::{TextAlign, WhiteSpace};

#[must_use]
pub(super) fn align(
    text_align: TextAlign,
    line: &[&Token],
    runs: &[Run],
    free: f32,
    wrapped: bool,
) -> (f32, f32) {
    match text_align {
        TextAlign::Right => (free, 0.0),
        TextAlign::Center => (free / 2.0, 0.0),
        TextAlign::Justify if wrapped && free > 0.0 => (0.0, stretch(line, runs, free)),
        TextAlign::Left | TextAlign::Justify => (0.0, 0.0),
    }
}

fn stretch(line: &[&Token], runs: &[Run], free: f32) -> f32 {
    let keeps_spacing = line
        .iter()
        .filter_map(|token| runs.get(token.run))
        .any(|run| match run.white_space {
            WhiteSpace::Pre | WhiteSpace::PreWrap => true,
            WhiteSpace::Normal | WhiteSpace::Nowrap | WhiteSpace::PreLine => false,
        });
    let spaces = line
        .iter()
        .skip(1)
        .filter(|token| token.space_before)
        .count();
    match u16::try_from(spaces) {
        Ok(spaces) if spaces > 0 && !keeps_spacing => free / f32::from(spaces),
        _ => 0.0,
    }
}

#[must_use]
pub(crate) fn assemble(line: &[&Token], stretch: f32) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for (position, token) in line.iter().enumerate() {
        let spaced = position > 0 && token.space_before;
        if spaced {
            let advance = token.space_advance + stretch;
            append(
                &mut pieces,
                token.space_run.unwrap_or(token.run),
                " ",
                token.space_positioned.clone(),
                advance,
                false,
            );
            if let Some(last) = pieces.last_mut() {
                last.closing_space = token.space_owner.map(|owner| (owner, advance));
            }
        }
        append(
            &mut pieces,
            token.run,
            &token.word,
            token.word_positioned.clone(),
            token.word_advance,
            spaced && stretch > 0.0,
        );
    }
    pieces
}

fn append(
    pieces: &mut Vec<Piece>,
    run: usize,
    text: &str,
    positioned: Option<crate::contracts::PositionedRun>,
    width: f32,
    fresh: bool,
) {
    if let Some(last) = pieces.last_mut()
        && !fresh
        && last.run == run
        && last.positioned.is_some() == positioned.is_some()
    {
        last.text.push_str(text);
        last.width += width;
        last.closing_space = None;
        if let (Some(existing), Some(next)) = (&mut last.positioned, positioned) {
            existing.append(next);
        }
    } else {
        pieces.push(Piece {
            run,
            text: text.to_owned(),
            positioned,
            width,
            closing_space: None,
        });
    }
}
