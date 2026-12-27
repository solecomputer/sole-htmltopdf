use super::contracts::Property;
use super::declarations::{Outcome, keyword};
use crate::contracts::TextAlign;

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "text-align-last" {
        return None;
    }
    let value = match keyword(parser).as_deref() {
        Some("auto") => None,

        Some("left" | "start") => Some(TextAlign::Left),
        Some("right" | "end") => Some(TextAlign::Right),
        Some("center") => Some(TextAlign::Center),
        Some("justify") => Some(TextAlign::Justify),
        _ => return Some(Outcome::Malformed),
    };
    Some(Outcome::Value(Property::TextAlignLast(value)))
}
