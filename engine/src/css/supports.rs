use crate::contracts::BoxWidthRules;

const MAX_DEPTH: u32 = 8;

#[must_use]
pub(super) fn holds(condition: &str, widths: BoxWidthRules) -> bool {
    condition_holds(condition.trim(), widths, 0)
}

fn words_and_groups(text: &str) -> Option<Vec<Piece<'_>>> {
    let mut pieces = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let rest = text.get(index..)?;
        let current = rest.chars().next()?;
        if current.is_whitespace() {
            index += current.len_utf8();
        } else if current == '(' || starts_function(rest) {
            let open = rest.find('(')?;
            let name = rest.get(..open)?.trim();
            let mut depth = 0_u32;
            let mut close = None;
            for (position, character) in outside_quotes(rest).filter(|(at, _)| *at >= open) {
                match character {
                    '(' => depth = depth.saturating_add(1),
                    ')' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            close = Some(position);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let close = close?;
            pieces.push(Piece::Group {
                name,
                inner: rest.get(open + 1..close)?,
            });
            index += close + 1;
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            pieces.push(Piece::Word(rest.get(..end)?));
            index += end;
        }
    }
    Some(pieces)
}

fn outside_quotes(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    text.char_indices().filter(move |&(_, character)| {
        if escaped {
            escaped = false;
            return false;
        }
        if character == '\\' {
            escaped = true;
            return false;
        }
        match quote {
            Some(open) => {
                if character == open {
                    quote = None;
                }
                false
            }
            None => {
                if character == '"' || character == '\'' {
                    quote = Some(character);
                    false
                } else {
                    true
                }
            }
        }
    })
}

fn starts_function(rest: &str) -> bool {
    let name_end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(rest.len());
    name_end > 0
        && rest
            .get(name_end..)
            .is_some_and(|tail| tail.starts_with('('))
}

enum Piece<'a> {
    Word(&'a str),
    Group { name: &'a str, inner: &'a str },
}

fn condition_holds(text: &str, widths: BoxWidthRules, depth: u32) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    let Some(pieces) = words_and_groups(text) else {
        return false;
    };
    let mut iterator = pieces.iter();
    match iterator.next() {
        Some(Piece::Word(word)) if word.eq_ignore_ascii_case("not") => {
            matches!(
                (iterator.next(), iterator.next()),
                (Some(group @ Piece::Group { .. }), None) if !group_holds(group, widths, depth)
            )
        }
        Some(first @ Piece::Group { .. }) => {
            let mut joiner: Option<bool> = None;
            let mut result = group_holds(first, widths, depth);
            while let Some(piece) = iterator.next() {
                let Piece::Word(word) = piece else {
                    return false;
                };
                let this = if word.eq_ignore_ascii_case("and") {
                    true
                } else if word.eq_ignore_ascii_case("or") {
                    false
                } else {
                    return false;
                };
                if joiner.is_some_and(|earlier| earlier != this) {
                    return false;
                }
                joiner = Some(this);
                let Some(next @ Piece::Group { .. }) = iterator.next() else {
                    return false;
                };
                let value = group_holds(next, widths, depth);
                result = if this {
                    result && value
                } else {
                    result || value
                };
            }
            result
        }
        _ => false,
    }
}

fn group_holds(piece: &Piece<'_>, widths: BoxWidthRules, depth: u32) -> bool {
    let Piece::Group { name, inner } = piece else {
        return false;
    };
    if name.is_empty() {
        let trimmed = inner.trim();

        if trimmed.contains(':') && !trimmed.starts_with('(') && !is_negation(trimmed) {
            return declaration_supported(trimmed, widths);
        }
        return condition_holds(trimmed, widths, depth.saturating_add(1));
    }
    if name.eq_ignore_ascii_case("selector") {
        return crate::selector::parse_list(inner).is_ok();
    }
    false
}

fn is_negation(text: &str) -> bool {
    text.get(..3)
        .is_some_and(|head| head.eq_ignore_ascii_case("not"))
        && text
            .get(3..)
            .is_some_and(|tail| tail.starts_with(char::is_whitespace))
}

fn declaration_supported(text: &str, widths: BoxWidthRules) -> bool {
    let parsed = super::declarations::parse_declarations(text, widths);
    parsed.names.len() == 1 && parsed.malformed.total == 0 && parsed.unsupported.total == 0
}
