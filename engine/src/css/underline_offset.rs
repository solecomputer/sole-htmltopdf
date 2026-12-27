use super::contracts::Property;
use super::declarations::{Outcome, parse_length_value};
use crate::contracts::Spacing;

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "text-underline-offset" {
        return None;
    }
    if let Ok(length) = parser.try_parse(parse_length_value) {
        return Some(Outcome::Value(Property::UnderlineOffset(Some(length))));
    }
    if let Ok(percent) = parser.try_parse(cssparser::Parser::expect_percentage) {
        return Some(Outcome::Value(Property::UnderlineOffset(Some(
            Spacing::em(percent),
        ))));
    }
    Some(match super::declarations::keyword(parser).as_deref() {
        Some("auto") => Outcome::Value(Property::UnderlineOffset(None)),
        Some("from-font") => Outcome::Translated {
            property: Property::UnderlineOffset(None),
            what: "text-underline-offset: from-font (the default offset is drawn)".to_owned(),
        },
        _ => Outcome::Malformed,
    })
}
