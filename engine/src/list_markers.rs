use crate::contracts::ListStyleType;

const ROMAN_LIMIT: i32 = 3999;

const LATIN: &str = "abcdefghijklmnopqrstuvwxyz";

const GREEK: &str = "αβγδεζηθικλμνξοπρστυφχψω";

const DECIMAL_PAD_WIDTH: usize = 2;

pub(crate) struct Numbering {
    next: i32,
    step: i32,
}

impl Numbering {
    pub(crate) fn starting(start: Option<i32>) -> Self {
        Self {
            next: start.unwrap_or(1),
            step: 1,
        }
    }

    pub(crate) fn reversed(start: Option<i32>, items: usize) -> Self {
        Self {
            next: start.unwrap_or_else(|| i32::try_from(items).unwrap_or(i32::MAX)),
            step: -1,
        }
    }

    pub(crate) fn take(&mut self, value: Option<i32>) -> i32 {
        let number = value.unwrap_or(self.next);
        self.next = number.saturating_add(self.step);
        number
    }
}

pub(crate) fn shape(kind: ListStyleType) -> Option<crate::contracts::MarkerShape> {
    match kind {
        ListStyleType::Square => Some(crate::contracts::MarkerShape::Square),
        ListStyleType::Circle => Some(crate::contracts::MarkerShape::Circle),
        ListStyleType::None
        | ListStyleType::Disc
        | ListStyleType::Decimal
        | ListStyleType::DecimalLeadingZero
        | ListStyleType::LowerAlpha
        | ListStyleType::UpperAlpha
        | ListStyleType::LowerGreek
        | ListStyleType::LowerRoman
        | ListStyleType::UpperRoman => None,
    }
}

#[must_use]
pub(crate) fn text(kind: ListStyleType, number: i32) -> Option<String> {
    match kind {
        ListStyleType::None => None,
        ListStyleType::Disc | ListStyleType::Circle | ListStyleType::Square => {
            Some(numeral(kind, number))
        }
        ListStyleType::Decimal
        | ListStyleType::DecimalLeadingZero
        | ListStyleType::LowerAlpha
        | ListStyleType::UpperAlpha
        | ListStyleType::LowerGreek
        | ListStyleType::LowerRoman
        | ListStyleType::UpperRoman => Some(format!("{}.", numeral(kind, number))),
    }
}

#[must_use]
pub(crate) fn numeral(kind: ListStyleType, number: i32) -> String {
    let digits = || number.to_string();
    match kind {
        ListStyleType::None => String::new(),
        ListStyleType::Disc => "\u{2022}".to_owned(),
        ListStyleType::Circle => "\u{25e6}".to_owned(),
        ListStyleType::Square => "\u{25aa}".to_owned(),
        ListStyleType::Decimal => digits(),

        ListStyleType::DecimalLeadingZero => format!("{number:0DECIMAL_PAD_WIDTH$}"),
        ListStyleType::LowerAlpha => letters(number, LATIN).unwrap_or_else(digits),
        ListStyleType::UpperAlpha => {
            letters(number, LATIN).map_or_else(digits, |s| s.to_ascii_uppercase())
        }
        ListStyleType::LowerGreek => letters(number, GREEK).unwrap_or_else(digits),
        ListStyleType::LowerRoman => roman(number).unwrap_or_else(digits),
        ListStyleType::UpperRoman => roman(number).map_or_else(digits, |s| s.to_ascii_uppercase()),
    }
}

#[must_use]
fn letters(number: i32, alphabet: &str) -> Option<String> {
    let mut left = usize::try_from(number).ok().filter(|n| *n > 0)?;
    let radix = std::num::NonZeroUsize::new(alphabet.chars().count())?.get();
    let mut reversed = Vec::new();
    while left > 0 {
        left -= 1;
        reversed.push(alphabet.chars().nth(left % radix)?);
        left /= radix;
    }
    Some(reversed.into_iter().rev().collect())
}

fn roman(number: i32) -> Option<String> {
    if !(1..=ROMAN_LIMIT).contains(&number) {
        return None;
    }
    let mut left = number;
    let mut written = String::new();
    for (value, numeral) in [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ] {
        while left >= value {
            written.push_str(numeral);
            left -= value;
        }
    }
    Some(written)
}

pub(crate) fn html_integer(raw: &str) -> Option<i32> {
    let trimmed = raw.trim_start();
    let (sign, rest) = match trimmed.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    format!("{sign}{digits}").parse().ok()
}
