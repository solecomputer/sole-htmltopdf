use super::contracts::{DeclaredGap, FlexContainerUpdate, FlexItemUpdate, Property};
use super::declarations::{Outcome, keyword, parse_length_value};

#[allow(
    clippy::too_many_lines,
    reason = "one exhaustive declaration dispatch keeps the bounded flex grammar and each named refusal visible together"
)]
pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if let Some(outcome) = refused_alignment(name, parser) {
        return Some(outcome);
    }
    let outcome = match name {
        "flex-direction" => match keyword(parser).as_deref() {
            Some("row") => Outcome::Value(Property::FlexContainer(FlexContainerUpdate::Direction(
                crate::contracts::FlexDirection::Row,
            ))),
            Some("column") => Outcome::Value(Property::FlexContainer(
                FlexContainerUpdate::Direction(crate::contracts::FlexDirection::Column),
            )),
            Some("row-reverse" | "column-reverse") => {
                Outcome::Refused("flex-direction: reverse".to_owned())
            }
            _ => Outcome::Malformed,
        },
        "flex-wrap" => match keyword(parser).as_deref() {
            Some("nowrap") => Outcome::Value(Property::FlexContainer(FlexContainerUpdate::Nowrap)),
            Some("wrap" | "wrap-reverse") => Outcome::Refused("flex-wrap: wrap".to_owned()),
            _ => Outcome::Malformed,
        },
        "justify-content" => parse_justify(parser)
            .map(|value| Property::FlexContainer(FlexContainerUpdate::Justify(value)))
            .map_or(Outcome::Malformed, Outcome::Value),
        "align-items" => match parse_align(parser, false) {
            Ok(Some(value)) => Outcome::Value(Property::FlexContainer(
                FlexContainerUpdate::AlignItems(value),
            )),
            Ok(None) | Err(()) => Outcome::Malformed,
        },
        "align-self" => match parse_align(parser, true) {
            Ok(value) => Outcome::Value(Property::FlexItem(FlexItemUpdate::AlignSelf(value))),
            Err(()) => Outcome::Malformed,
        },
        "row-gap" => row_gap_outcome(parser),
        "column-gap" => column_gap_outcome(parser),
        "gap" => gap_shorthand_outcome(parser),
        "flex-grow" => parse_factor(parser)
            .map(|value| Property::FlexItem(FlexItemUpdate::Grow(value)))
            .map_or(Outcome::Malformed, Outcome::Value),
        "flex-shrink" => parse_factor(parser)
            .map(|value| Property::FlexItem(FlexItemUpdate::Shrink(value)))
            .map_or(Outcome::Malformed, Outcome::Value),
        "flex-basis" => parse_basis(parser)
            .map(|value| Property::FlexItem(FlexItemUpdate::Basis(value)))
            .map_or(Outcome::Malformed, Outcome::Value),
        "flex" => match parse_flex(parser) {
            FlexShorthand::Used {
                grow,
                shrink,
                basis,
            } => Outcome::Value(Property::FlexItem(FlexItemUpdate::Flex {
                grow,
                shrink,
                basis,
            })),
            FlexShorthand::BasisFirst => {
                Outcome::Refused("flex: basis-first multi-token form".to_owned())
            }
            FlexShorthand::Malformed => Outcome::Malformed,
        },
        "order" => match parser.expect_integer() {
            Ok(_) => Outcome::Refused("order".to_owned()),
            Err(_) => Outcome::Malformed,
        },
        _ => return None,
    };
    Some(outcome)
}

fn refused_alignment(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    let phrases: &[&[&str]] = match name {
        "justify-content" => &[
            &["normal"],
            &["left"],
            &["right"],
            &["stretch"],
            &["safe", "center"],
            &["unsafe", "center"],
        ],
        "align-items" | "align-self" => &[
            &["baseline"],
            &["first", "baseline"],
            &["last", "baseline"],
            &["normal"],
            &["self-start"],
            &["self-end"],
        ],
        _ => return None,
    };
    refused_phrase(parser, phrases).map(|value| Outcome::Refused(format!("{name}: {value}")))
}

fn parse_justify(parser: &mut cssparser::Parser<'_, '_>) -> Option<crate::contracts::FlexJustify> {
    use crate::contracts::FlexJustify as Value;
    match keyword(parser)?.as_str() {
        "flex-start" | "start" => Some(Value::Start),
        "flex-end" | "end" => Some(Value::End),
        "center" => Some(Value::Center),
        "space-between" => Some(Value::SpaceBetween),
        "space-around" => Some(Value::SpaceAround),
        "space-evenly" => Some(Value::SpaceEvenly),
        _ => None,
    }
}

fn refused_phrase(parser: &mut cssparser::Parser<'_, '_>, phrases: &[&[&str]]) -> Option<String> {
    for phrase in phrases {
        if parser
            .try_parse(|input| {
                for word in *phrase {
                    input.expect_ident_matching(word)?;
                }
                input.expect_exhausted()
            })
            .is_ok()
        {
            return Some(phrase.join(" "));
        }
    }
    None
}

#[derive(Clone, Copy)]
enum GapComponent {
    Normal,
    Length(crate::contracts::Spacing),

    Percent(f32),
}

fn gap_component(parser: &mut cssparser::Parser<'_, '_>) -> Option<GapComponent> {
    if parser
        .try_parse(|input| input.expect_ident_matching("normal"))
        .is_ok()
    {
        return Some(GapComponent::Normal);
    }

    if let Ok(fraction) = parser.try_parse(cssparser::Parser::expect_percentage) {
        return (fraction.is_finite() && fraction >= 0.0)
            .then_some(GapComponent::Percent(fraction));
    }
    non_negative(parser.try_parse(parse_length_value).ok()?).map(GapComponent::Length)
}

fn rem_refusal(parser: &mut cssparser::Parser<'_, '_>, name: &str) -> Option<Outcome> {
    let start = parser.state();
    let mut contains_rem = false;
    while let Ok(token) = parser.next() {
        contains_rem |= matches!(
            token,
            cssparser::Token::Dimension { unit, .. } if unit.eq_ignore_ascii_case("rem")
        );
    }
    parser.reset(&start);
    contains_rem.then(|| Outcome::Refused(format!("{name}: rem")))
}

fn row_gap_outcome(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    if let Some(refused) = rem_refusal(parser, "row-gap") {
        return refused;
    }
    let row = match gap_component(parser) {
        Some(GapComponent::Normal) => crate::contracts::Spacing::points(0.0),
        Some(GapComponent::Length(spacing)) => spacing,
        Some(GapComponent::Percent(_)) => {
            return Outcome::Refused("row-gap: percentage".to_owned());
        }
        None => return Outcome::Malformed,
    };
    Outcome::Value(Property::FlexContainer(FlexContainerUpdate::RowGap(row)))
}

fn column_gap_outcome(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    if let Some(refused) = rem_refusal(parser, "column-gap") {
        return refused;
    }
    match gap_component(parser) {
        Some(component) => Outcome::Value(Property::FlexContainer(FlexContainerUpdate::ColumnGap(
            declared(component),
        ))),
        None => Outcome::Malformed,
    }
}

fn gap_shorthand_outcome(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    if let Some(refused) = rem_refusal(parser, "gap") {
        return refused;
    }
    let Some(first) = gap_component(parser) else {
        return Outcome::Malformed;
    };
    let column = parser
        .try_parse(|input| gap_component(input).ok_or(()))
        .unwrap_or(first);
    let row = match first {
        GapComponent::Normal => crate::contracts::Spacing::points(0.0),
        GapComponent::Length(spacing) => spacing,
        GapComponent::Percent(_) => return Outcome::Refused("gap: percentage".to_owned()),
    };
    Outcome::Value(Property::FlexContainer(FlexContainerUpdate::Gap(
        row,
        declared(column),
    )))
}

fn declared(component: GapComponent) -> DeclaredGap {
    match component {
        GapComponent::Normal => DeclaredGap::Normal,
        GapComponent::Length(spacing) => DeclaredGap::Length(spacing),
        GapComponent::Percent(fraction) => DeclaredGap::Percent(fraction),
    }
}

fn parse_align(
    parser: &mut cssparser::Parser<'_, '_>,
    allow_auto: bool,
) -> Result<Option<crate::contracts::FlexAlign>, ()> {
    use crate::contracts::FlexAlign as Value;
    match keyword(parser).as_deref() {
        Some("auto") if allow_auto => Ok(None),
        Some("stretch") => Ok(Some(Value::Stretch)),
        Some("flex-start" | "start") => Ok(Some(Value::Start)),
        Some("flex-end" | "end") => Ok(Some(Value::End)),
        Some("center") => Ok(Some(Value::Center)),
        _ => Err(()),
    }
}

fn parse_factor(parser: &mut cssparser::Parser<'_, '_>) -> Option<crate::contracts::FlexFactor> {
    crate::contracts::FlexFactor::new(parser.expect_number().ok()?)
}

fn non_negative(spacing: crate::contracts::Spacing) -> Option<crate::contracts::Spacing> {
    (spacing.points >= 0.0 && spacing.em >= 0.0).then_some(spacing)
}

fn parse_basis(parser: &mut cssparser::Parser<'_, '_>) -> Option<crate::contracts::FlexBasis> {
    use crate::contracts::FlexBasis as Basis;
    if parser
        .try_parse(|input| input.expect_ident_matching("auto"))
        .is_ok()
    {
        return Some(Basis::Auto);
    }
    if parser
        .try_parse(|input| input.expect_ident_matching("content"))
        .is_ok()
    {
        return Some(Basis::Content);
    }
    if let Ok(value) = parser.try_parse(cssparser::Parser::expect_percentage) {
        return (value >= 0.0).then_some(Basis::Percent(value));
    }
    non_negative(parser.try_parse(parse_length_value).ok()?).map(Basis::Fixed)
}

enum FlexShorthand {
    Used {
        grow: crate::contracts::FlexFactor,
        shrink: crate::contracts::FlexFactor,
        basis: crate::contracts::FlexBasis,
    },
    BasisFirst,
    Malformed,
}

fn parse_flex(parser: &mut cssparser::Parser<'_, '_>) -> FlexShorthand {
    use crate::contracts::{FlexBasis as Basis, FlexFactor as Factor};
    if parser
        .try_parse(|input| input.expect_ident_matching("none"))
        .is_ok()
    {
        return FlexShorthand::Used {
            grow: Factor::ZERO,
            shrink: Factor::ZERO,
            basis: Basis::Auto,
        };
    }

    let start = parser.state();
    let Some(grow) = parse_factor(parser) else {
        parser.reset(&start);
        return if parse_basis(parser).is_some() && !parser.is_exhausted() {
            FlexShorthand::BasisFirst
        } else {
            parser.reset(&start);
            match parse_basis(parser) {
                Some(basis) => FlexShorthand::Used {
                    grow: Factor::ONE,
                    shrink: Factor::ONE,
                    basis,
                },
                None => FlexShorthand::Malformed,
            }
        };
    };

    let shrink = parser
        .try_parse(|input| parse_factor(input).ok_or(()))
        .unwrap_or(Factor::ONE);
    let basis = parser
        .try_parse(|input| parse_basis(input).ok_or(()))
        .unwrap_or(Basis::Fixed(crate::contracts::Spacing::points(0.0)));
    FlexShorthand::Used {
        grow,
        shrink,
        basis,
    }
}
