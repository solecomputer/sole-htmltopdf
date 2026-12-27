use super::contracts::Property;
use super::declarations::{Outcome, parse_length_value};
use crate::contracts::{Corner, CornerSpec, RadiusLength, RadiusSpec};

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    let corner = match name {
        "border-radius" => None,
        "border-top-left-radius" => Some(Corner::TopLeft),
        "border-top-right-radius" => Some(Corner::TopRight),
        "border-bottom-right-radius" => Some(Corner::BottomRight),
        "border-bottom-left-radius" => Some(Corner::BottomLeft),
        _ => return None,
    };
    if let Some(keyword) = super::border::css_wide_keyword(parser) {
        return Some(Outcome::Refused(format!("{name}: {keyword}")));
    }
    Some(match corner {
        None => match shorthand(parser) {
            Some(spec) => Outcome::Value(Property::BorderRadius(spec)),
            None => Outcome::Malformed,
        },
        Some(corner) => match longhand(parser) {
            Some(spec) => Outcome::Value(Property::BorderCornerRadius(corner, spec)),
            None => Outcome::Malformed,
        },
    })
}

fn component(parser: &mut cssparser::Parser<'_, '_>) -> Option<RadiusLength> {
    if let Ok(percent) = parser.try_parse(cssparser::Parser::expect_percentage) {
        return RadiusLength::new_percent(percent * 100.0);
    }
    parse_length_value(parser)
        .ok()
        .and_then(RadiusLength::new_length)
}

fn components(parser: &mut cssparser::Parser<'_, '_>) -> Option<Vec<RadiusLength>> {
    let mut found = Vec::with_capacity(4);
    while found.len() < 4 {
        match parser.try_parse(component_or_none) {
            Ok(Some(value)) => found.push(value),
            Ok(None) => return None,
            Err(()) => break,
        }
    }
    (!found.is_empty()).then_some(found)
}

fn component_or_none(parser: &mut cssparser::Parser<'_, '_>) -> Result<Option<RadiusLength>, ()> {
    let before = parser.state();
    if let Some(value) = component(parser) {
        return Ok(Some(value));
    }
    parser.reset(&before);
    if parser.is_exhausted() || parser.try_parse(|p| p.expect_delim('/')).is_ok() {
        parser.reset(&before);
        Err(())
    } else {
        let _ = parser.next();
        Ok(None)
    }
}

fn spread(values: &[RadiusLength]) -> Option<[RadiusLength; 4]> {
    match *values {
        [a] => Some([a, a, a, a]),
        [a, b] => Some([a, b, a, b]),
        [a, b, c] => Some([a, b, c, b]),
        [a, b, c, d] => Some([a, b, c, d]),
        _ => None,
    }
}

fn shorthand(parser: &mut cssparser::Parser<'_, '_>) -> Option<RadiusSpec> {
    let horizontal = spread(&components(parser)?)?;
    let vertical = if parser.try_parse(|p| p.expect_delim('/')).is_ok() {
        spread(&components(parser)?)?
    } else {
        horizontal
    };
    let corner = |index: usize| -> Option<CornerSpec> {
        Some(CornerSpec {
            horizontal: *horizontal.get(index)?,
            vertical: *vertical.get(index)?,
        })
    };
    Some(RadiusSpec {
        top_left: corner(0)?,
        top_right: corner(1)?,
        bottom_right: corner(2)?,
        bottom_left: corner(3)?,
    })
}

fn longhand(parser: &mut cssparser::Parser<'_, '_>) -> Option<CornerSpec> {
    let found = components(parser)?;
    match *found.as_slice() {
        [h] => Some(CornerSpec {
            horizontal: h,
            vertical: h,
        }),
        [h, v] => Some(CornerSpec {
            horizontal: h,
            vertical: v,
        }),
        _ => None,
    }
}
