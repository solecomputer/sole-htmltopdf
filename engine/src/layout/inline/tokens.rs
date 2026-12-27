use super::contracts::{LineContext, Run, Token};
use crate::contracts::WhiteSpace;
use crate::fragments::AnchorId;
use unicode_segmentation::UnicodeSegmentation;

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
                    if run.word_wrap.breaks_all() {
                        for (offset, character) in word.graphemes(true).enumerate() {
                            let owner = if offset == 0 { owner } else { None };
                            push(&mut tokens, runs, index, character, owner, 0);
                        }
                    } else {
                        push(&mut tokens, runs, index, word, owner, 0);
                    }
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
                    if run.word_wrap.breaks_all() {
                        let body = chunk.trim_end_matches(' ');
                        let cut = body
                            .grapheme_indices(true)
                            .next_back()
                            .map_or(0, |(offset, _)| offset);
                        let (head, tail) = chunk.split_at_checked(cut).unwrap_or(("", chunk));
                        for (offset, character) in head.graphemes(true).enumerate() {
                            let owner = if offset == 0 { space_pending } else { None };
                            push(&mut tokens, runs, index, character, owner, 0);
                        }
                        let owner = if head.is_empty() { space_pending } else { None };
                        push(&mut tokens, runs, index, tail, owner, trailing);
                    } else {
                        push(&mut tokens, runs, index, chunk, space_pending, trailing);
                    }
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
        fresh_line: false,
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

impl Run {
    #[must_use]
    fn wrapping_text(&self) -> bool {
        self.picture.is_none() && self.white_space.wraps()
    }

    #[must_use]
    pub(crate) fn needs_split(
        &self,
        context: LineContext,
        room: f32,
        advance: impl FnOnce() -> f32,
    ) -> bool {
        use crate::contracts::WordWrap;
        let allowed = match self.word_wrap {
            WordWrap::Anywhere | WordWrap::BreakWord => true,
            WordWrap::OrdinaryOnly => matches!(context, LineContext::Ordinary),
            WordWrap::Normal | WordWrap::BreakAll => false,
        };
        allowed && self.wrapping_text() && advance() > room
    }

    #[must_use]
    fn anywhere(&self) -> bool {
        self.wrapping_text() && self.word_wrap == crate::contracts::WordWrap::Anywhere
    }
}

pub(crate) fn clusters(text: &str) -> impl Iterator<Item = &str> {
    text.graphemes(true)
}

impl Token {
    #[must_use]
    pub(crate) fn anywhere_minimum(&self, runs: &[Run]) -> Option<f32> {
        let run = runs.get(self.run);
        debug_assert!(run.is_some());
        let run = run?;
        if !run.anywhere() {
            return None;
        }
        let widest = clusters(self.word.trim_end_matches(' '))
            .map(|cluster| run.width_of(cluster))
            .fold(0.0, f32::max);
        Some(widest.min((self.word_advance - self.hang).max(0.0)))
    }
}

#[must_use]
pub(crate) fn break_overflowing(tokens: Vec<Token>, runs: &[Run], room: f32) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
    for (position, token) in tokens.into_iter().enumerate() {
        let breakable = runs.get(token.run).is_some_and(|run| {
            run.needs_split(LineContext::Ordinary, room, || {
                token.word_advance - token.hang
            })
        }) && !token.word.trim_end_matches(' ').is_empty();
        if breakable {
            let fresh = position == 0 || token.space_before;
            out.extend(split_characters(token, runs, fresh));
        } else {
            out.push(token);
        }
    }
    out
}

fn split_characters(token: Token, runs: &[Run], fresh: bool) -> Vec<Token> {
    let Some(run) = runs.get(token.run) else {
        return vec![token];
    };
    let body = token.word.trim_end_matches(' ');
    let trailing = token.word.strip_prefix(body).unwrap_or_default();
    let clusters: Vec<&str> = clusters(body).collect();
    let count = clusters.len();
    let mut marks_before = Some(token.marks_before.clone());
    let mut marks_after = Some(token.marks_after.clone());
    let mut out = Vec::with_capacity(count);
    for (position, cluster) in clusters.into_iter().enumerate() {
        let last = position + 1 == count;
        let text = if last {
            format!("{cluster}{trailing}")
        } else {
            cluster.to_owned()
        };
        let (word_advance, word_positioned) = run.position(&text);
        let first = position == 0;
        out.push(Token {
            keep: first && token.keep,
            fresh_line: first && fresh,
            run: token.run,
            word: text,
            space_before: first && token.space_before,
            space_owner: if first { token.space_owner } else { None },
            space_run: if first { token.space_run } else { None },
            word_advance,
            word_positioned,
            space_advance: if first { token.space_advance } else { 0.0 },
            space_positioned: if first {
                token.space_positioned.clone()
            } else {
                None
            },
            marks_before: if first {
                marks_before.take().unwrap_or_default()
            } else {
                Vec::new()
            },
            marks_after: if last {
                marks_after.take().unwrap_or_default()
            } else {
                Vec::new()
            },
            hang: if last { token.hang } else { 0.0 },
        });
    }
    out
}
