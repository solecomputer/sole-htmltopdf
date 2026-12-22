use std::ffi::OsStr;

use crate::contracts::{Error, Orientation};

#[must_use = "an invalid outline depth must be reported"]
pub(crate) fn parse_outline_depth(
    value: &OsStr,
) -> Result<(sole_htmltopdf::BookmarkDepth, bool), Error> {
    let invalid = || Error::InvalidValue {
        name: "--outline-depth",
        value: value.to_str().unwrap_or("<non-UTF8>").to_owned(),
        expected: "a whole number of heading levels, such as 4",
    };
    let number = value
        .to_str()
        .ok_or_else(invalid)?
        .trim_ascii()
        .parse::<i64>()
        .map_err(|_| invalid())?;
    let depth = match number.clamp(1, 6) {
        1 => sole_htmltopdf::BookmarkDepth::One,
        2 => sole_htmltopdf::BookmarkDepth::Two,
        3 => sole_htmltopdf::BookmarkDepth::Three,
        4 => sole_htmltopdf::BookmarkDepth::Four,
        5 => sole_htmltopdf::BookmarkDepth::Five,

        _ => sole_htmltopdf::BookmarkDepth::Six,
    };
    Ok((depth, !(1..=6).contains(&number)))
}

#[must_use = "invalid modern DPI must be reported"]
pub(crate) fn parse_dpi(value: &OsStr) -> Result<sole_htmltopdf::DeviceDpi, Error> {
    let invalid = || Error::InvalidValue {
        name: "--dpi",
        value: value.to_str().unwrap_or("<non-UTF8>").to_owned(),
        expected: "a positive integer from 1 to 4294967295, such as 96",
    };
    let text = value.to_str().ok_or_else(invalid)?.trim_ascii();
    let digits = text.strip_prefix('+').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid());
    }
    let number = digits.parse::<u32>().map_err(|_| invalid())?;
    sole_htmltopdf::DeviceDpi::try_new(number).map_err(|_| invalid())
}

#[must_use = "invalid orientation values must be reported"]
pub(crate) fn parse_orientation(value: String, name: &'static str) -> Result<Orientation, Error> {
    if value.eq_ignore_ascii_case("Landscape") {
        Ok(Orientation::Landscape)
    } else if value.eq_ignore_ascii_case("Portrait") {
        Ok(Orientation::Portrait)
    } else {
        Err(Error::InvalidValue {
            name,
            value,
            expected: "Portrait or Landscape",
        })
    }
}

pub(crate) fn points(text: &str, name: &'static str) -> Result<f32, Error> {
    let trimmed = text.trim();
    let number = trimmed.strip_suffix("pt").unwrap_or(trimmed).trim();
    let invalid = || Error::InvalidValue {
        name,
        value: text.to_owned(),
        expected: "a font size in points, such as 12 or 12pt",
    };
    let value: f32 = number.parse().map_err(|_| invalid())?;
    if !value.is_finite() || value <= 0.0 {
        return Err(invalid());
    }
    Ok(value)
}

pub(crate) fn unit(text: &str, name: &'static str) -> Result<f32, Error> {
    let trimmed = text.trim();
    let split = trimmed
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(trimmed.len());
    let (number, suffix) = trimmed.split_at(split);
    let invalid = || Error::InvalidValue {
        name,
        value: text.to_owned(),
        expected: "a length such as 10mm, 1cm, 1in, 72pt or 96px",
    };
    let value: f32 = number.parse().map_err(|_| invalid())?;

    if !value.is_finite() || value < 0.0 {
        return Err(invalid());
    }
    let points = match suffix.trim().to_ascii_lowercase().as_str() {
        "" | "mm" | "millimeter" => value * 72.0 / 25.4,
        "cm" | "centimeter" => value * 720.0 / 25.4,
        "m" | "meter" => value * 72_000.0 / 25.4,
        "in" | "inch" => value * 72.0,
        "pt" | "point" => value,
        "pc" | "pica" => value * 12.0,
        "didot" => value * 1.07,
        "cicero" => value * 12.84,

        "px" | "pixel" => value * 72.0 / 96.0,
        _ => return Err(invalid()),
    };
    Ok(points)
}
