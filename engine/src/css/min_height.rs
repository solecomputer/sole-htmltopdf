use super::contracts::Property;
use super::declarations::{Outcome, parse_width};

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "min-height" {
        return None;
    }
    Some(match parse_width(parser) {
        Ok(width) => Outcome::Value(Property::MinHeight(width)),
        Err(()) => Outcome::Malformed,
    })
}
