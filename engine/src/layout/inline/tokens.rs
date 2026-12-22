use super::contracts::{Run, Token};
use crate::contracts::WhiteSpace;
use crate::fragments::AnchorId;

pub(super) fn words(text: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    text.split_ascii_whitespace()
        .enumerate()
        .flat_map(|(position, word)| {
            crate::line_break::units(word)
                .into_iter()
                .enumerate()
                .map(move |(part, unit)| (position, part, unit))
        })
}

#[must_use]
pub(crate) fn tokenize_placed(runs: &[Run]) -> (Vec<Token>, Vec<AnchorId>) {
    let mut tokens = tokenize(runs);
    let mut unplaced = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        if !run.anchors.is_empty() {
            match tokens.iter().position(|token| token.run >= index) {
                Some(position) => {
                    if let Some(token) = tokens.get_mut(position) {
                        token.marks_before.extend(run.anchors.iter().copied());
                    }
                }
                None => match tokens.last_mut() {
                    Some(last) => last.marks_after.extend(run.anchors.iter().copied()),
                    None => unplaced.extend(run.anchors.iter().copied()),
                },
            }
        }
        if !run.anchors_after.is_empty() {
            match tokens.iter().rposition(|token| token.run <= index) {
                Some(position) => {
                    if let Some(token) = tokens.get_mut(position) {
                        token.marks_after.extend(run.anchors_after.iter().copied());
                    }
                }
                None => match tokens.first_mut() {
                    Some(first) => first.marks_before.extend(run.anchors_after.iter().copied()),
                    None => unplaced.extend(run.anchors_after.iter().copied()),
                },
            }
        }
    }
    (tokens, unplaced)
}

#[must_use]
pub(crate) fn tokenize(runs: &[Run]) -> Vec<Token> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut space_pending: Option<usize> = None;
    for (index, run) in runs.iter().enumerate() {
        debug_assert!(
            run.link
                .as_ref()
                .is_none_or(|target| target.external_str() != Some("")),
            "only validated non-empty targets reach layout"
        );
        if run.picture.is_some() {
            push(&mut tokens, runs, index, "", space_pending, 0);
            space_pending = None;
            continue;
        }
        match run.white_space {
            WhiteSpace::Normal | WhiteSpace::PreLine => {
                if run.text.starts_with(|c: char| c.is_ascii_whitespace()) {
                    space_pending.get_or_insert(index);
                }
                for (position, part, word) in words(&run.text) {
                    let owner = if part > 0 {
                        None
                    } else if position > 0 {
                        Some(index)
                    } else {
                        space_pending
                    };
                    push(&mut tokens, runs, index, word, owner, 0);
                    space_pending = None;
                }
                if run.text.ends_with(|c: char| c.is_ascii_whitespace()) {
                    space_pending.get_or_insert(index);
                }
            }

            WhiteSpace::Nowrap => {
                if run.text.starts_with(|c: char| c.is_ascii_whitespace()) {
                    space_pending.get_or_insert(index);
                }
                let joined = run.text.split_ascii_whitespace().collect::<Vec<_>>();
                if !joined.is_empty() {
                    push(
                        &mut tokens,
                        runs,
                        index,
                        &joined.join(" "),
                        space_pending,
                        0,
                    );
                    space_pending = None;
                }
                if run.text.ends_with(|c: char| c.is_ascii_whitespace()) {
                    space_pending.get_or_insert(index);
                }
            }

            WhiteSpace::Pre => {
                push(&mut tokens, runs, index, &run.text, space_pending, 0);
                space_pending = None;
            }

            WhiteSpace::PreWrap => {
                for chunk in run.text.split_inclusive(' ') {
                    let trailing = chunk.len() - chunk.trim_end_matches(' ').len();
                    push(&mut tokens, runs, index, chunk, space_pending, trailing);
                    space_pending = None;
                }
            }
        }
    }
    tokens
}

fn push(
    tokens: &mut Vec<Token>,
    runs: &[Run],
    index: usize,
    word: &str,
    owner: Option<usize>,
    trailing: usize,
) {
    let Some(run) = runs.get(index) else {
        return;
    };
    let (word_advance, word_positioned) = run
        .picture
        .as_ref()
        .map_or_else(|| run.position(word), |picture| (picture.width(), None));
    let previous = tokens.last().map(|token| token.run);

    let after_shape = previous
        .and_then(|previous| runs.get(previous))
        .is_some_and(|previous| previous.marks.draws_a_shape());
    let space_run = if after_shape {
        owner.or(previous)
    } else {
        previous.or(owner)
    };
    let (space_advance, space_positioned) = space_run
        .and_then(|space_run| runs.get(space_run))
        .map_or((0.0, None), |owner| owner.position(" "));

    let keep = !run.white_space.wraps()
        && previous
            .and_then(|previous| runs.get(previous))
            .is_some_and(|previous| !previous.white_space.wraps());
    let hang = if trailing == 0 {
        0.0
    } else {
        run.width_of(&" ".repeat(trailing))
    };
    tokens.push(Token {
        run: index,
        word: word.to_owned(),
        space_before: owner.is_some() && !tokens.is_empty(),
        space_owner: owner,
        space_run,
        word_advance,
        word_positioned,
        space_advance,
        space_positioned,
        marks_before: Vec::new(),
        marks_after: Vec::new(),
        keep,
        hang,
    });
}

#[must_use]
pub(crate) fn unbroken(first: &Token, after: &[Token], first_width: f32) -> f32 {
    let mut width = first_width;
    let mut hang = first.hang;
    for token in after.iter().take_while(|token| token.keep) {
        let space = if token.space_before {
            token.space_advance
        } else {
            0.0
        };
        width += space + token.word_advance;
        hang = token.hang;
    }
    width - hang
}

#[must_use]
pub(crate) fn hanging<'a>(from_end: impl Iterator<Item = &'a Token>) -> f32 {
    let mut width = 0.0;
    for token in from_end {
        width += token.hang;
        if !token.word.trim_end_matches(' ').is_empty() {
            break;
        }
    }
    width
}
