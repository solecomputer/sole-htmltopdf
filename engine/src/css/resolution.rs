use super::contracts::MediaValue;
use crate::contracts::{MediaResolution, Zoom};
use cssparser::{Parser, ParserInput, Token};
use std::cmp::Ordering;
use std::num::NonZeroU128;

const MAX_SIGNIFICANT_DIGITS: usize = 32;

const MAX_DECIMAL_EXPONENT: i64 = 10_000;

#[derive(Debug, Clone, Copy)]
enum Operation {
    Equal,
    Minimum,
    Maximum,
}

#[derive(Debug)]
struct Magnitude {
    coefficient: NonZeroU128,
    exponent: i32,
}

#[derive(Debug)]
enum Threshold {
    Infinite,
    Negative,
    Zero,
    Positive(Magnitude),
}

#[derive(Debug, Clone, Copy)]
enum Unit {
    Dpi,
    Dpcm,
    Dppx,
}

impl Magnitude {
    #[must_use]
    fn scaled(self, multiplier: u32, exponent: i32) -> Option<Self> {
        Some(Self {
            coefficient: NonZeroU128::new(
                self.coefficient.get().checked_mul(u128::from(multiplier))?,
            )?,
            exponent: self.exponent.checked_add(exponent)?,
        })
    }

    #[must_use]
    fn compare(&self, other: &Self) -> Ordering {
        let magnitude = i64::from(self.exponent) + i64::from(self.coefficient.ilog10() + 1);
        let other_magnitude = i64::from(other.exponent) + i64::from(other.coefficient.ilog10() + 1);
        match magnitude.cmp(&other_magnitude) {
            Ordering::Less => Ordering::Less,
            Ordering::Greater => Ordering::Greater,
            Ordering::Equal => {
                let left = self.coefficient.to_string();
                let right = other.coefficient.to_string();
                let digits = left.len().max(right.len());
                left.bytes()
                    .chain(std::iter::repeat(b'0'))
                    .take(digits)
                    .cmp(right.bytes().chain(std::iter::repeat(b'0')).take(digits))
            }
        }
    }
}

impl Unit {
    #[must_use]
    fn from_name(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("dpi") {
            Some(Self::Dpi)
        } else if name.eq_ignore_ascii_case("dpcm") {
            Some(Self::Dpcm)
        } else if name.eq_ignore_ascii_case("dppx") || name.eq_ignore_ascii_case("x") {
            Some(Self::Dppx)
        } else {
            None
        }
    }

    #[must_use]
    fn convert(self, value: Threshold) -> Option<Threshold> {
        match value {
            Threshold::Infinite => Some(Threshold::Infinite),
            Threshold::Negative => Some(Threshold::Negative),
            Threshold::Zero => Some(Threshold::Zero),
            Threshold::Positive(value) => {
                let converted = match self {
                    Self::Dpi => value,
                    Self::Dpcm => value.scaled(254, -2)?,
                    Self::Dppx => value.scaled(96, 0)?,
                };
                Some(Threshold::Positive(converted))
            }
        }
    }
}

#[must_use]
pub(crate) fn evaluate(source: &str, resolution: MediaResolution) -> MediaValue {
    if matches!(resolution, MediaResolution::Unsupported) {
        return MediaValue::Unsupported;
    }
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    let Ok(name) = parser.expect_ident() else {
        return MediaValue::Unsupported;
    };
    let operation = if name.eq_ignore_ascii_case("resolution") {
        Operation::Equal
    } else if name.eq_ignore_ascii_case("min-resolution") {
        Operation::Minimum
    } else if name.eq_ignore_ascii_case("max-resolution") {
        Operation::Maximum
    } else {
        return MediaValue::Unsupported;
    };
    if parser.is_exhausted() {
        return match operation {
            Operation::Equal => MediaValue::Known(true),
            Operation::Minimum | Operation::Maximum => MediaValue::Malformed,
        };
    }
    if parser.expect_colon().is_err() {
        return MediaValue::Unsupported;
    }
    let Some(value) = source.get(parser.position().byte_index()..) else {
        return MediaValue::Malformed;
    };
    let threshold = match parse_threshold(value) {
        Ok(value) => value,
        Err(reason) => return reason,
    };
    let Some(comparison) = compare_target(resolution, threshold) else {
        return MediaValue::Unsupported;
    };
    MediaValue::Known(match operation {
        Operation::Equal => comparison == Ordering::Equal,
        Operation::Minimum => comparison != Ordering::Less,
        Operation::Maximum => comparison != Ordering::Greater,
    })
}

#[must_use = "unsupported or malformed resolution must be reported"]
fn parse_threshold(source: &str) -> Result<Threshold, MediaValue> {
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    loop {
        let start = parser.position();
        let unit = match parser.next_including_whitespace_and_comments() {
            Ok(Token::WhiteSpace(_) | Token::Comment(_)) => continue,
            Ok(Token::Ident(name)) if name.eq_ignore_ascii_case("infinite") => {
                return if parser.is_exhausted() {
                    Ok(Threshold::Infinite)
                } else {
                    Err(MediaValue::Malformed)
                };
            }
            Ok(Token::Dimension { unit, .. }) => {
                Unit::from_name(unit).ok_or(MediaValue::Malformed)?
            }
            Ok(Token::Function(_) | Token::ParenthesisBlock) => {
                return Err(MediaValue::Unsupported);
            }
            Ok(_) | Err(_) => return Err(MediaValue::Malformed),
        };
        let numeric = number_text(parser.slice_from(start)).ok_or(MediaValue::Malformed)?;
        let value = parse_number(numeric).ok_or(MediaValue::Unsupported)?;
        if !parser.is_exhausted() {
            return Err(MediaValue::Malformed);
        }
        return unit.convert(value).ok_or(MediaValue::Unsupported);
    }
}

#[must_use]
fn number_text(source: &str) -> Option<&str> {
    let bytes = source.as_bytes();
    let mut cursor = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
        cursor += 1;
    }
    if bytes.get(cursor) == Some(&b'.')
        && bytes
            .get(cursor.checked_add(1)?)
            .is_some_and(u8::is_ascii_digit)
    {
        cursor += 1;
        while bytes.get(cursor).is_some_and(u8::is_ascii_digit) {
            cursor += 1;
        }
    }
    if matches!(bytes.get(cursor), Some(b'e' | b'E')) {
        let mut end = cursor.checked_add(1)?;
        if matches!(bytes.get(end), Some(b'+' | b'-')) {
            end += 1;
        }
        if bytes.get(end).is_some_and(u8::is_ascii_digit) {
            while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                end += 1;
            }
            cursor = end;
        }
    }
    source.get(..cursor).filter(|value| !value.is_empty())
}

#[must_use]
fn parse_number(source: &str) -> Option<Threshold> {
    let negative = source.starts_with('-');
    let unsigned = source.strip_prefix(['+', '-']).unwrap_or(source);
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
    let fractional = mantissa
        .split_once('.')
        .map_or(0, |(_, digits)| digits.len());
    let mut coefficient = 0_u128;
    let mut significant = 0_usize;
    let mut trailing = 0_usize;
    for digit in mantissa.bytes().filter(|byte| *byte != b'.') {
        if !digit.is_ascii_digit() {
            return None;
        }
        if digit == b'0' {
            if coefficient != 0 {
                trailing = trailing.checked_add(1)?;
            }
            continue;
        }
        let next = significant.checked_add(trailing)?.checked_add(1)?;
        if next > MAX_SIGNIFICANT_DIGITS {
            return None;
        }
        for _ in 0..trailing {
            coefficient = coefficient.checked_mul(10)?;
        }
        coefficient = coefficient
            .checked_mul(10)?
            .checked_add(u128::from(digit - b'0'))?;
        significant = next;
        trailing = 0;
    }
    let Some(coefficient) = NonZeroU128::new(coefficient) else {
        return Some(Threshold::Zero);
    };
    let exponent = exponent
        .parse::<i64>()
        .ok()?
        .checked_sub(i64::try_from(fractional).ok()?)?
        .checked_add(i64::try_from(trailing).ok()?)?;
    if !(-MAX_DECIMAL_EXPONENT..=MAX_DECIMAL_EXPONENT).contains(&exponent) {
        return None;
    }
    if negative {
        Some(Threshold::Negative)
    } else {
        Some(Threshold::Positive(Magnitude {
            coefficient,
            exponent: i32::try_from(exponent).ok()?,
        }))
    }
}

#[must_use]
fn compare_target(target: MediaResolution, threshold: Threshold) -> Option<Ordering> {
    match target {
        MediaResolution::Unsupported => None,
        MediaResolution::NativeInfinite => Some(match threshold {
            Threshold::Infinite => Ordering::Equal,
            Threshold::Negative | Threshold::Zero | Threshold::Positive(_) => Ordering::Greater,
        }),
        MediaResolution::Device { dpi, zoom } => match threshold {
            Threshold::Infinite => Some(Ordering::Less),
            Threshold::Negative | Threshold::Zero => Some(Ordering::Greater),
            Threshold::Positive(threshold) => {
                let value = canonical_zoom(zoom)?.scaled(dpi.get(), 0)?;
                Some(value.compare(&threshold))
            }
        },
    }
}

#[must_use]
fn canonical_zoom(zoom: Zoom) -> Option<Magnitude> {
    match parse_number(&zoom.get().to_string())? {
        Threshold::Positive(value) => Some(value),
        Threshold::Infinite | Threshold::Negative | Threshold::Zero => None,
    }
}
