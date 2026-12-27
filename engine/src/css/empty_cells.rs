use super::contracts::Property;
use super::declarations::{Outcome, keyword};
use crate::contracts::{CaptionSide, EmptyCells};

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name == "caption-side" {
        return Some(match keyword(parser).as_deref() {
            Some("top" | "block-start") => Outcome::Value(Property::CaptionSide(CaptionSide::Top)),
            Some("bottom" | "block-end") => {
                Outcome::Value(Property::CaptionSide(CaptionSide::Bottom))
            }
            Some(other) => Outcome::Refused(format!("caption-side: {other}")),
            None => Outcome::Malformed,
        });
    }
    if name != "empty-cells" {
        return None;
    }
    Some(match keyword(parser).as_deref() {
        Some("show") => Outcome::Value(Property::EmptyCells(EmptyCells::Show)),
        Some("hide") => Outcome::Value(Property::EmptyCells(EmptyCells::Hide)),
        _ => Outcome::Malformed,
    })
}
