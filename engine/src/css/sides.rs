use super::contracts::Property;
use super::declarations::{Outcome, parse_length_value};
use crate::contracts::PageEdge;

pub(super) fn value_of(
    name: &str,
    parser: &mut cssparser::Parser<'_, '_>,
    rules: crate::contracts::BoxWidthRules,
) -> Option<Outcome> {
    let (property, side) = name.split_once('-')?;
    let padding = match property {
        "margin" => false,
        "padding" => true,
        _ => return None,
    };
    let edge = match side {
        "top" => PageEdge::Top,
        "right" => PageEdge::Right,
        "bottom" => PageEdge::Bottom,
        "left" => PageEdge::Left,
        _ => return None,
    };
    if !padding
        && parser
            .try_parse(|input| input.expect_ident_matching("auto"))
            .is_ok()
    {
        return Some(match rules {
            crate::contracts::BoxWidthRules::Refused => Outcome::Refused(format!("{name}: auto")),
            crate::contracts::BoxWidthRules::Admitted => Outcome::Value(Property::MarginSide(
                edge,
                crate::contracts::MarginValue::Auto,
            )),
        });
    }
    Some(match parse_length_value(parser) {
        Ok(length) if padding => Outcome::Value(Property::PaddingSide(edge, length)),
        Ok(length) => Outcome::Value(Property::MarginSide(
            edge,
            crate::contracts::MarginValue::Length(length),
        )),
        Err(_) => Outcome::Malformed,
    })
}
