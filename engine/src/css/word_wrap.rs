use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::{OverflowWrap, WordBreak};

pub(super) fn value_of(
    name: &str,
    parser: &mut cssparser::Parser<'_, '_>,
    rules: crate::contracts::BoxWidthRules,
) -> Option<Outcome> {
    if !matches!(name, "overflow-wrap" | "word-wrap" | "word-break") {
        return None;
    }
    let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) else {
        return Some(Outcome::Malformed);
    };
    let word = word.to_ascii_lowercase();
    let modern = rules == crate::contracts::BoxWidthRules::Admitted;
    Some(match (name, word.as_str()) {
        ("word-break", "normal") => Outcome::Value(Property::WordBreak(WordBreak::Normal)),
        ("word-break", "break-all") => Outcome::Value(Property::WordBreak(WordBreak::BreakAll)),
        ("word-break", "break-word") if modern => {
            Outcome::Value(Property::WordBreak(WordBreak::Anywhere))
        }
        ("word-break", "break-word") => {
            Outcome::Value(Property::WordBreak(WordBreak::OrdinaryOnly))
        }
        ("word-break", _) => Outcome::Refused(format!("{name}: {word}")),
        (_, "normal") => Outcome::Value(Property::OverflowWrap(OverflowWrap::Normal)),
        (_, "anywhere") if modern => Outcome::Value(Property::OverflowWrap(OverflowWrap::Anywhere)),
        (_, "break-word") if modern => {
            Outcome::Value(Property::OverflowWrap(OverflowWrap::BreakWord))
        }
        (_, "break-word" | "anywhere") => {
            Outcome::Value(Property::OverflowWrap(OverflowWrap::OrdinaryOnly))
        }
        _ => Outcome::Malformed,
    })
}
