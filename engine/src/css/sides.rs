use super::contracts::Property;
use super::declarations::{Outcome, parse_length_value};
use crate::contracts::{MarginValue, PageEdge, Spacing};

#[derive(Clone, Copy)]
enum Sides {
    One(PageEdge),
    Axis { start: PageEdge, end: PageEdge },
}

fn sides_of(side: &str) -> Option<Sides> {
    Some(match side {
        "top" | "block-start" => Sides::One(PageEdge::Top),
        "right" | "inline-end" => Sides::One(PageEdge::Right),
        "bottom" | "block-end" => Sides::One(PageEdge::Bottom),
        "left" | "inline-start" => Sides::One(PageEdge::Left),
        "inline" => Sides::Axis {
            start: PageEdge::Left,
            end: PageEdge::Right,
        },
        "block" => Sides::Axis {
            start: PageEdge::Top,
            end: PageEdge::Bottom,
        },
        _ => return None,
    })
}

fn margin_value(
    parser: &mut cssparser::Parser<'_, '_>,
    rules: crate::contracts::BoxWidthRules,
) -> Result<MarginValue, bool> {
    if parser
        .try_parse(|input| input.expect_ident_matching("auto"))
        .is_ok()
    {
        return match rules {
            crate::contracts::BoxWidthRules::Refused => Err(true),
            crate::contracts::BoxWidthRules::Admitted => Ok(MarginValue::Auto),
        };
    }
    parse_length_value(parser)
        .map(MarginValue::Length)
        .map_err(|_| false)
}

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
    let sides = sides_of(side)?;
    if padding {
        return Some(padding_outcome(sides, parser));
    }

    let first = margin_value(parser, rules);
    let second = match sides {
        Sides::Axis { .. } if !parser.is_exhausted() => margin_value(parser, rules),
        Sides::One(_) | Sides::Axis { .. } => first,
    };
    Some(match (first, second) {
        (Err(true), _) | (_, Err(true)) => Outcome::Refused(format!("{name}: auto")),
        (Err(false), _) | (_, Err(false)) => Outcome::Malformed,
        (Ok(one), Ok(two)) => Outcome::Value(match sides {
            Sides::One(edge) => Property::MarginSide(edge, one),
            Sides::Axis { start, end } => Property::MarginSides([(start, one), (end, two)]),
        }),
    })
}

fn padding_outcome(sides: Sides, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let Ok(first) = parse_length_value(parser) else {
        return Outcome::Malformed;
    };
    if first.is_negative() {
        return Outcome::Malformed;
    }
    match sides {
        Sides::One(edge) => Outcome::Value(Property::PaddingSide(edge, first)),
        Sides::Axis { start, end } => {
            let second: Spacing = if parser.is_exhausted() {
                first
            } else {
                match parse_length_value(parser) {
                    Ok(length) => length,
                    Err(_) => return Outcome::Malformed,
                }
            };
            if second.is_negative() {
                return Outcome::Malformed;
            }
            Outcome::Value(Property::PaddingSides([(start, first), (end, second)]))
        }
    }
}
