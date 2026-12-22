use super::contracts::Property;
use super::declarations::{Outcome, parse_width};

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "min-width" {
        return None;
    }
    if parser
        .try_parse(|p| p.expect_ident_matching("none"))
        .is_ok()
    {
        return Some(Outcome::Malformed);
    }
    Some(match parse_width(parser) {
        Ok(width) => Outcome::Value(Property::MinWidth(width)),
        Err(()) => Outcome::Malformed,
    })
}
