use super::contracts::Property;
use super::declarations::{Outcome, parse_width};
use crate::contracts::Width;

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "max-height" {
        return None;
    }
    if parser
        .try_parse(|p| p.expect_ident_matching("none"))
        .is_ok()
    {
        return Some(Outcome::Value(Property::MaxHeight(Width::Auto)));
    }

    if parser
        .try_parse(|p| p.expect_ident_matching("auto"))
        .is_ok()
    {
        return Some(Outcome::Malformed);
    }
    Some(match parse_width(parser) {
        Ok(width) => Outcome::Value(Property::MaxHeight(width)),
        Err(()) => Outcome::Malformed,
    })
}
