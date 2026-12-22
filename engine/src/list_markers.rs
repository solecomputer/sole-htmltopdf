use crate::contracts::ListStyleType;

const ROMAN_LIMIT: i32 = 3999;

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
        | ListStyleType::LowerAlpha
        | ListStyleType::UpperAlpha
        | ListStyleType::LowerRoman
        | ListStyleType::UpperRoman => None,
    }
}

pub(crate) fn text(kind: ListStyleType, number: i32) -> Option<String> {
    let digits = || format!("{number}.");
    Some(match kind {
        ListStyleType::None => return None,
        ListStyleType::Disc => "\u{2022}".to_owned(),
        ListStyleType::Circle => "\u{25e6}".to_owned(),
        ListStyleType::Square => "\u{25aa}".to_owned(),
        ListStyleType::Decimal => digits(),
        ListStyleType::LowerAlpha => letters(number).map_or_else(digits, |s| format!("{s}.")),
        ListStyleType::UpperAlpha => {
            letters(number).map_or_else(digits, |s| format!("{}.", s.to_ascii_uppercase()))
        }
        ListStyleType::LowerRoman => roman(number).map_or_else(digits, |s| format!("{s}.")),
        ListStyleType::UpperRoman => {
            roman(number).map_or_else(digits, |s| format!("{}.", s.to_ascii_uppercase()))
        }
    })
}

fn letters(number: i32) -> Option<String> {
    let mut left = u32::try_from(number).ok().filter(|n| *n > 0)?;
    let mut reversed = Vec::new();
    while left > 0 {
        left -= 1;
        reversed.push(char::from_u32(u32::from('a') + left % 26)?);
        left /= 26;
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
