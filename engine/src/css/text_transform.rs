use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::TextTransform;

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "text-transform" {
        return None;
    }
    let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) else {
        return Some(Outcome::Malformed);
    };
    let value = match word.to_ascii_lowercase().as_str() {
        "none" => TextTransform::None,
        "uppercase" => TextTransform::Uppercase,
        "lowercase" => TextTransform::Lowercase,
        "capitalize" => TextTransform::Capitalize,
        other => return Some(Outcome::Refused(format!("{name}: {other}"))),
    };
    Some(Outcome::Value(Property::TextTransform(value)))
}
