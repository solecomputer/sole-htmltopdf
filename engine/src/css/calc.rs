use cssparser::{ParseError, Parser, Token};

use super::contracts::MAX_LENGTH_POINTS;
use crate::contracts::Spacing;

const MAX_DEPTH: usize = 8;

const MAX_FACTORS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Operation {
    Add,
    Subtract,
    Min,
    Max,
}

impl Operation {
    fn apply(self, a: f32, b: f32) -> f32 {
        match self {
            Self::Add => a + b,
            Self::Subtract => a - b,
            Self::Min => a.min(b),
            Self::Max => a.max(b),
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum SpecifiedLength {
    Linear(Spacing),
    Scale(Box<Self>, f32),
    Pair(Box<Self>, Operation, Box<Self>),
}

impl SpecifiedLength {
    #[must_use]
    pub(crate) fn negative_for_any_font(&self) -> bool {
        self.strictly_signed(true)
    }

    fn strictly_signed(&self, negative: bool) -> bool {
        match self {
            Self::Linear(value) => {
                let oriented = if negative { value.scaled(-1.0) } else { *value };
                !oriented.is_zero() && !oriented.is_negative()
            }
            Self::Scale(inner, scale) => {
                *scale != 0.0 && inner.strictly_signed(negative != scale.is_sign_negative())
            }
            Self::Pair(a, op, b) => match op {
                Operation::Add => a.strictly_signed(negative) && b.strictly_signed(negative),
                Operation::Subtract => a.strictly_signed(negative) && b.strictly_signed(!negative),
                Operation::Min | Operation::Max => {
                    if matches!(op, Operation::Min) == negative {
                        a.strictly_signed(negative) || b.strictly_signed(negative)
                    } else {
                        a.strictly_signed(negative) && b.strictly_signed(negative)
                    }
                }
            },
        }
    }

    #[must_use]
    pub(crate) fn needs_font(&self) -> bool {
        !matches!(self, Self::Linear(value) if value.is_absolute())
    }

    #[must_use]
    pub(crate) fn resolve(&self, font: crate::contracts::FontSize) -> Option<f32> {
        let points = match self {
            Self::Linear(value) => value.resolve(font).ok()?.get(),
            Self::Scale(value, k) => value.resolve(font)? * k,
            Self::Pair(a, op, b) => op.apply(a.resolve(font)?, b.resolve(font)?),
        };
        points.is_finite().then_some(points)
    }

    fn pair(self, op: Operation, other: Self) -> Option<Self> {
        if let (Self::Linear(a), Self::Linear(b)) = (&self, &other) {
            let folded = match op {
                Operation::Add => a.combined(*b, 1.0),
                Operation::Subtract => a.combined(*b, -1.0),
                Operation::Min | Operation::Max if a.is_absolute() && b.is_absolute() => {
                    Spacing::points(op.apply(a.points, b.points))
                }
                Operation::Min | Operation::Max => {
                    return Some(Self::Pair(Box::new(self), op, Box::new(other)));
                }
            };
            return bounded(folded).map(Self::Linear);
        }
        Some(Self::Pair(Box::new(self), op, Box::new(other)))
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Quantity {
    Length(SpecifiedLength),
    Number(f32),
}

#[derive(Clone, Copy)]
pub(crate) enum Function {
    Calc,
    Min,
    Max,
    Clamp,
}

#[must_use]
pub(crate) fn function(name: &str) -> Option<Function> {
    if name.eq_ignore_ascii_case("calc") {
        Some(Function::Calc)
    } else if name.eq_ignore_ascii_case("min") {
        Some(Function::Min)
    } else if name.eq_ignore_ascii_case("max") {
        Some(Function::Max)
    } else if name.eq_ignore_ascii_case("clamp") {
        Some(Function::Clamp)
    } else {
        None
    }
}

pub(super) fn length_of(value: f32, unit: &str) -> Option<Spacing> {
    let spacing = match unit.to_ascii_lowercase().as_str() {
        "em" => Spacing::em(value),
        "rem" => Spacing::rem(value),
        "pt" => Spacing::points(value),
        "px" => Spacing::points(value * 72.0 / 96.0),
        "in" => Spacing::points(value * 72.0),
        "cm" => Spacing::points(value * 72.0 / 2.54),
        "mm" => Spacing::points(value * 72.0 / 25.4),

        "q" => Spacing::points(value * 72.0 / 101.6),
        "pc" => Spacing::points(value * 12.0),
        _ => return None,
    };
    bounded(spacing)
}

fn bounded(spacing: Spacing) -> Option<Spacing> {
    spacing.within(MAX_LENGTH_POINTS).then_some(spacing)
}

impl Quantity {
    fn combined(self, other: Self, op: Operation) -> Option<Self> {
        match (self, other) {
            (Self::Length(a), Self::Length(b)) => a.pair(op, b).map(Self::Length),
            (Self::Number(a), Self::Number(b)) => {
                let value = op.apply(a, b);
                value.is_finite().then_some(Self::Number(value))
            }
            (Self::Length(_), Self::Number(_)) | (Self::Number(_), Self::Length(_)) => None,
        }
    }

    fn times(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => {
                let product = a * b;
                product.is_finite().then_some(Self::Number(product))
            }
            (Self::Length(length), Self::Number(factor))
            | (Self::Number(factor), Self::Length(length)) => scaled(length, factor),
            (Self::Length(_), Self::Length(_)) => None,
        }
    }

    fn divided_by(self, other: &Self) -> Option<Self> {
        let Self::Number(divisor) = *other else {
            return None;
        };
        if divisor == 0.0 || !divisor.is_finite() {
            return None;
        }
        match self {
            Self::Number(value) => {
                let quotient = value / divisor;
                quotient.is_finite().then_some(Self::Number(quotient))
            }
            Self::Length(length) => scaled(length, 1.0 / divisor),
        }
    }
}

fn scaled(length: SpecifiedLength, factor: f32) -> Option<Quantity> {
    if !factor.is_finite() {
        return None;
    }
    Some(Quantity::Length(match length {
        SpecifiedLength::Linear(value) => SpecifiedLength::Linear(bounded(value.scaled(factor))?),
        SpecifiedLength::Scale(..) | SpecifiedLength::Pair(..) => {
            SpecifiedLength::Scale(Box::new(length), factor)
        }
    }))
}

fn bad<'i>(parser: &Parser<'i, '_>) -> ParseError<'i, ()> {
    parser.new_custom_error(())
}

#[must_use = "invalid math must reject the declaration"]
pub(crate) fn parse_block<'i>(
    parser: &mut Parser<'i, '_>,
    kind: Function,
) -> Result<Quantity, ParseError<'i, ()>> {
    let mut factors = 0;
    parser.parse_nested_block(|inner| arguments(inner, kind, 0, &mut factors))
}

fn arguments<'i>(
    p: &mut Parser<'i, '_>,
    kind: Function,
    depth: usize,
    factors: &mut usize,
) -> Result<Quantity, ParseError<'i, ()>> {
    match kind {
        Function::Calc => sum(p, depth, factors),
        Function::Min | Function::Max => {
            let op = if matches!(kind, Function::Min) {
                Operation::Min
            } else {
                Operation::Max
            };
            let mut answer = sum(p, depth, factors)?;
            while p.try_parse(Parser::expect_comma).is_ok() {
                answer = answer
                    .combined(sum(p, depth, factors)?, op)
                    .ok_or_else(|| bad(p))?;
            }
            Ok(answer)
        }
        Function::Clamp => {
            let lower = if p
                .try_parse(|input| input.expect_ident_matching("none"))
                .is_ok()
            {
                None
            } else {
                Some(sum(p, depth, factors)?)
            };
            p.expect_comma()?;
            let mut value = sum(p, depth, factors)?;
            p.expect_comma()?;
            if p.try_parse(|input| input.expect_ident_matching("none"))
                .is_err()
            {
                value = value
                    .combined(sum(p, depth, factors)?, Operation::Min)
                    .ok_or_else(|| bad(p))?;
            }

            if let Some(low) = lower {
                value = value.combined(low, Operation::Max).ok_or_else(|| bad(p))?;
            }
            Ok(value)
        }
    }
}

fn sum<'i>(
    parser: &mut Parser<'i, '_>,
    depth: usize,
    factors: &mut usize,
) -> Result<Quantity, ParseError<'i, ()>> {
    let mut total = product(parser, depth, factors)?;
    loop {
        let Ok(sign) = parser.try_parse(|input| {
            if !matches!(input.next_including_whitespace()?, Token::WhiteSpace(_)) {
                return Err(bad(input));
            }
            let operation = if input.try_parse(|p| p.expect_delim('+')).is_ok() {
                Operation::Add
            } else {
                input.expect_delim('-')?;
                Operation::Subtract
            };
            if !matches!(input.next_including_whitespace()?, Token::WhiteSpace(_)) {
                return Err(bad(input));
            }
            Ok(operation)
        }) else {
            return Ok(total);
        };
        let next = product(parser, depth, factors)?;
        total = total.combined(next, sign).ok_or_else(|| bad(parser))?;
    }
}

fn product<'i>(
    parser: &mut Parser<'i, '_>,
    depth: usize,
    factors: &mut usize,
) -> Result<Quantity, ParseError<'i, ()>> {
    let mut total = factor(parser, depth, factors)?;
    loop {
        if parser.try_parse(|p| p.expect_delim('*')).is_ok() {
            let next = factor(parser, depth, factors)?;
            total = total.times(next).ok_or_else(|| bad(parser))?;
        } else if parser.try_parse(|p| p.expect_delim('/')).is_ok() {
            let next = factor(parser, depth, factors)?;
            total = total.divided_by(&next).ok_or_else(|| bad(parser))?;
        } else {
            return Ok(total);
        }
    }
}

fn factor<'i>(
    parser: &mut Parser<'i, '_>,
    depth: usize,
    factors: &mut usize,
) -> Result<Quantity, ParseError<'i, ()>> {
    *factors += 1;
    if *factors > MAX_FACTORS {
        return Err(bad(parser));
    }
    let token = parser.next()?.clone();
    match token {
        Token::Dimension { value, unit, .. } => length_of(value, &unit)
            .map(SpecifiedLength::Linear)
            .map(Quantity::Length)
            .ok_or_else(|| bad(parser)),
        Token::Number { value, .. } if value.is_finite() => Ok(Quantity::Number(value)),
        Token::ParenthesisBlock => nested(parser, depth, factors, Function::Calc),
        Token::Function(name) => nested(
            parser,
            depth,
            factors,
            function(&name).ok_or_else(|| bad(parser))?,
        ),

        Token::Number { .. }
        | Token::Percentage { .. }
        | Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Hash(_)
        | Token::IDHash(_)
        | Token::QuotedString(_)
        | Token::UnquotedUrl(_)
        | Token::Delim(_)
        | Token::WhiteSpace(_)
        | Token::Comment(_)
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch
        | Token::CDO
        | Token::CDC
        | Token::SquareBracketBlock
        | Token::CurlyBracketBlock
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => Err(bad(parser)),
    }
}

fn nested<'i>(
    parser: &mut Parser<'i, '_>,
    depth: usize,
    factors: &mut usize,
    kind: Function,
) -> Result<Quantity, ParseError<'i, ()>> {
    if depth + 1 > MAX_DEPTH {
        return Err(bad(parser));
    }
    parser.parse_nested_block(|inner| arguments(inner, kind, depth + 1, factors))
}
