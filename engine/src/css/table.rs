use super::contracts::Property;
use super::declarations::{Outcome, keyword, parse_length_value};
use crate::contracts::{BorderModel, Spacing, TableLayout};

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if !matches!(name, "border-collapse" | "border-spacing" | "table-layout") {
        return None;
    }

    if super::border::css_wide_keyword(parser).is_some() {
        return Some(Outcome::Refused(format!("{name}: a CSS-wide keyword")));
    }
    if name == "table-layout" {
        return Some(match keyword(parser).as_deref() {
            Some("auto") => Outcome::Value(Property::TableLayout(TableLayout::Auto)),
            Some("fixed") => Outcome::Value(Property::TableLayout(TableLayout::Fixed)),
            _ => Outcome::Malformed,
        });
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
            .filter(|value: &Spacing| !value.is_negative())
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
