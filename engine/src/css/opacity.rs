use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::Opacity;

#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "cssparser's token vocabulary is outside this crate; every token not listed is malformed here"
)]
pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "opacity" {
        return None;
    }
    let Ok(token) = parser.next().cloned() else {
        return Some(Outcome::Malformed);
    };
    let fraction = match token {
        cssparser::Token::Number { value, .. } => value,
        cssparser::Token::Percentage { unit_value, .. } => unit_value,
        cssparser::Token::Ident(word) => {
            return Some(match word.to_ascii_lowercase().as_str() {
                "initial" | "unset" => Outcome::Value(Property::Opacity(Some(Opacity::ONE))),
                "inherit" => Outcome::Value(Property::Opacity(None)),
                _ => Outcome::Malformed,
            });
        }
        _ => return Some(Outcome::Malformed),
    };
    Some(match Opacity::try_new(fraction) {
        Ok(opacity) => Outcome::Value(Property::Opacity(Some(opacity))),
        Err(_) => Outcome::Malformed,
    })
}
