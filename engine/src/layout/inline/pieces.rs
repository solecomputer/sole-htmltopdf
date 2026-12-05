use super::contracts::{Piece, Token};

#[must_use]
pub(crate) fn assemble(line: &[&Token]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for (position, token) in line.iter().enumerate() {
        if position > 0 && token.space_before {
            append(
                &mut pieces,
                token.space_run.unwrap_or(token.run),
                " ",
                token.space_positioned.clone(),
                token.space_advance,
            );
        }
        append(
            &mut pieces,
            token.run,
            &token.word,
            token.word_positioned.clone(),
            token.word_advance,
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
) {
    if let Some(last) = pieces.last_mut()
        && last.run == run
        && last.positioned.is_some() == positioned.is_some()
    {
        last.text.push_str(text);
        last.width += width;
        if let (Some(existing), Some(next)) = (&mut last.positioned, positioned) {
            existing.append(next);
        }
    } else {
        pieces.push(Piece {
            run,
            text: text.to_owned(),
            positioned,
            width,
        });
    }
}
