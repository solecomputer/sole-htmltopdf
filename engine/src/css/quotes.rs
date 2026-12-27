use std::sync::Arc;

use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::{MAX_MARK_BYTES, MAX_PAIRS, Quotes};

#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "cssparser's token vocabulary is outside this crate; every token not listed is malformed here"
)]
pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "quotes" {
        return None;
    }
    let mut marks: Vec<Arc<str>> = Vec::new();
    loop {
        let state = parser.state();
        let Ok(token) = parser.next().cloned() else {
            break;
        };
        match token {
            cssparser::Token::Delim('!') => {
                parser.reset(&state);
                break;
            }
            cssparser::Token::Ident(word) if marks.is_empty() => {
                let keyword = word.to_ascii_lowercase();
                let value = match keyword.as_str() {
                    "none" => Quotes::None,
                    "auto" => Quotes::Auto,
                    "inherit" | "initial" | "unset" | "revert" | "revert-layer" => {
                        return Some(Outcome::Refused(format!("quotes: {keyword}")));
                    }
                    _ => return Some(Outcome::Malformed),
                };
                return Some(Outcome::Value(Property::Quotes(value)));
            }
            cssparser::Token::QuotedString(text) => {
                if text.len() > MAX_MARK_BYTES {
                    return Some(Outcome::Refused(format!(
                        "quotes: a mark over {MAX_MARK_BYTES} bytes"
                    )));
                }
                marks.push(Arc::from(text.as_ref()));
            }
            _ => return Some(Outcome::Malformed),
        }
    }
    if marks.is_empty() || !marks.len().is_multiple_of(2) {
        return Some(Outcome::Malformed);
    }
    if marks.len() / 2 > MAX_PAIRS {
        return Some(Outcome::Refused(format!(
            "quotes: more than {MAX_PAIRS} pairs"
        )));
    }
    let pairs: Vec<(Arc<str>, Arc<str>)> = marks
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[open, close]| (open.clone(), close.clone()))
        .collect();
    Some(Outcome::Value(Property::Quotes(Quotes::Pairs(
        pairs.into(),
    ))))
}
