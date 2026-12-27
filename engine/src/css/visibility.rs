use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::Visibility;

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "visibility" {
        return None;
    }
    let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) else {
        return Some(Outcome::Malformed);
    };
    let value = match word.to_ascii_lowercase().as_str() {
        "visible" | "initial" => Some(Visibility::Visible),
        "hidden" => Some(Visibility::Hidden),

        "collapse" => Some(Visibility::Collapse),
        "inherit" | "unset" => None,
        _ => return Some(Outcome::Malformed),
    };
    Some(Outcome::Value(Property::Visibility(value)))
}
