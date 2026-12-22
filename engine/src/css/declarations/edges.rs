use super::parse_length_value;
use crate::contracts::{MarginEdges, MarginValue};

pub(crate) enum EdgeError {
    Auto,
    Malformed,
}

pub(crate) fn parse_edges(
    parser: &mut cssparser::Parser<'_, '_>,
) -> Result<crate::contracts::SpacingEdges, EdgeError> {
    use crate::contracts::SpacingEdges as Edges;

    let mut saw_auto = false;

    let mut values = Vec::new();
    while values.len() < 4 {
        if parser
            .try_parse(|p| p.expect_ident_matching("auto"))
            .is_ok()
        {
            saw_auto = true;
            continue;
        }
        let Ok(length) = parser.try_parse(parse_length_value) else {
            break;
        };
        values.push(length);
    }
    if saw_auto {
        return Err(EdgeError::Auto);
    }

    match values.as_slice() {
        [all] => Ok(Edges::uniform(*all)),
        [vertical, horizontal] => Ok(Edges {
            top: *vertical,
            right: *horizontal,
            bottom: *vertical,
            left: *horizontal,
        }),
        [top, horizontal, bottom] => Ok(Edges {
            top: *top,
            right: *horizontal,
            bottom: *bottom,
            left: *horizontal,
        }),
        [top, right, bottom, left] => Ok(Edges {
            top: *top,
            right: *right,
            bottom: *bottom,
            left: *left,
        }),
        _ => Err(EdgeError::Malformed),
    }
}

pub(crate) fn parse_margin_edges(
    parser: &mut cssparser::Parser<'_, '_>,
) -> Result<MarginEdges, ()> {
    let mut slots: Vec<MarginValue> = Vec::new();
    while slots.len() < 4 {
        if parser
            .try_parse(|p| p.expect_ident_matching("auto"))
            .is_ok()
        {
            slots.push(MarginValue::Auto);
            continue;
        }
        let Ok(length) = parser.try_parse(parse_length_value) else {
            break;
        };
        slots.push(MarginValue::Length(length));
    }

    match slots.as_slice() {
        [all] => Ok(MarginEdges {
            top: *all,
            right: *all,
            bottom: *all,
            left: *all,
        }),
        [vertical, horizontal] => Ok(MarginEdges {
            top: *vertical,
            right: *horizontal,
            bottom: *vertical,
            left: *horizontal,
        }),
        [top, horizontal, bottom] => Ok(MarginEdges {
            top: *top,
            right: *horizontal,
            bottom: *bottom,
            left: *horizontal,
        }),
        [top, right, bottom, left] => Ok(MarginEdges {
            top: *top,
            right: *right,
            bottom: *bottom,
            left: *left,
        }),
        _ => Err(()),
    }
}
