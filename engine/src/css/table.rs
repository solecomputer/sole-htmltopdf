use super::contracts::Property;
use super::declarations::{Outcome, keyword, parse_length_value};
use crate::contracts::{BorderModel, Spacing};

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "border-collapse" && name != "border-spacing" {
        return None;
    }

    if super::border::css_wide_keyword(parser).is_some() {
        return Some(Outcome::Refused(format!("{name}: a CSS-wide keyword")));
    }
    Some(if name == "border-collapse" {
        match keyword(parser).as_deref() {
            Some("separate") => Outcome::Value(Property::BorderCollapse(BorderModel::Separate)),
            Some("collapse") => Outcome::Value(Property::BorderCollapse(BorderModel::Collapse)),
            _ => Outcome::Malformed,
        }
    } else {
        spacing(parser)
    })
}

fn spacing(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let length = |parser: &mut cssparser::Parser<'_, '_>| {
        parser
            .try_parse(parse_length_value)
            .ok()
            .filter(|value: &Spacing| value.points >= 0.0 && value.em >= 0.0)
    };
    let Some(across) = length(parser) else {
        return Outcome::Malformed;
    };
    let down = if parser.is_exhausted() {
        Some(across)
    } else {
        length(parser)
    };
    match down {
        Some(down) if parser.is_exhausted() => {
            Outcome::Value(Property::BorderSpacing(across, down))
        }
        _ => Outcome::Malformed,
    }
}
