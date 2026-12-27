use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::{ListImage, ListPosition, ListStyleType};

pub(super) fn kind(word: &str) -> Option<ListStyleType> {
    Some(match word {
        "disc" => ListStyleType::Disc,
        "circle" => ListStyleType::Circle,
        "square" => ListStyleType::Square,
        "decimal" => ListStyleType::Decimal,
        "decimal-leading-zero" => ListStyleType::DecimalLeadingZero,
        "lower-alpha" | "lower-latin" => ListStyleType::LowerAlpha,
        "upper-alpha" | "upper-latin" => ListStyleType::UpperAlpha,
        "lower-greek" => ListStyleType::LowerGreek,
        "lower-roman" => ListStyleType::LowerRoman,
        "upper-roman" => ListStyleType::UpperRoman,
        "none" => ListStyleType::None,
        _ => return None,
    })
}

fn position(word: &str) -> Option<ListPosition> {
    match word {
        "inside" => Some(ListPosition::Inside),
        "outside" => Some(ListPosition::Outside),
        _ => None,
    }
}

pub(super) fn value_of(
    name: &str,
    parser: &mut cssparser::Parser<'_, '_>,
    base: Option<&std::path::Path>,
) -> Option<Outcome> {
    match name {
        "list-style" => Some(shorthand(parser, base)),
        "list-style-type" => Some(marker_only(name, parser)),
        "list-style-position" => Some(position_only(name, parser)),
        "list-style-image" => Some(image_only(name, parser, base)),
        _ => None,
    }
}

fn shorthand(parser: &mut cssparser::Parser<'_, '_>, base: Option<&std::path::Path>) -> Outcome {
    let mut marker = None;
    let mut position_found = None;
    let mut image = None;
    let mut words = 0_usize;
    loop {
        if let Ok(url) = parser.try_parse(cssparser::Parser::expect_url) {
            words += 1;
            if image.is_some() {
                return Outcome::Refused("list-style: url()".to_owned());
            }
            image = Some(ListImage::Url {
                href: url.to_string(),
                base: base.map(std::path::Path::to_path_buf),
            });
            continue;
        }
        let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) else {
            break;
        };
        let word = word.to_ascii_lowercase();
        words += 1;
        if let Some(value) = position(&word) {
            if position_found.is_some() {
                return Outcome::Refused(format!("list-style: {word}"));
            }
            position_found = Some(value);
        } else {
            match kind(&word) {
                Some(value) if marker.is_none() => marker = Some(value),
                _ => return Outcome::Refused(format!("list-style: {word}")),
            }
        }
    }
    if words == 0 {
        return Outcome::Refused("list-style".to_owned());
    }
    Outcome::Value(Property::ListStyleShorthand(
        marker.unwrap_or_default(),
        position_found.unwrap_or_default(),
        image.unwrap_or_default(),
    ))
}

fn image_only(
    name: &str,
    parser: &mut cssparser::Parser<'_, '_>,
    base: Option<&std::path::Path>,
) -> Outcome {
    if parser
        .try_parse(|input| input.expect_ident_matching("none"))
        .is_ok()
    {
        return Outcome::Value(Property::ListStyleImage(ListImage::None));
    }
    match parser.expect_url() {
        Ok(url) => Outcome::Value(Property::ListStyleImage(ListImage::Url {
            href: url.to_string(),
            base: base.map(std::path::Path::to_path_buf),
        })),
        Err(_) => Outcome::Refused(name.to_owned()),
    }
}

fn marker_only(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let mut found = None;
    while let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) {
        let word = word.to_ascii_lowercase();
        match kind(&word) {
            Some(value) if found.is_none() => found = Some(value),
            _ => return Outcome::Refused(format!("{name}: {word}")),
        }
    }
    if parser.try_parse(cssparser::Parser::expect_url).is_ok() {
        return Outcome::Refused(format!("{name}: url()"));
    }
    match found {
        Some(value) => Outcome::Value(Property::ListStyle(value)),
        None => Outcome::Refused(name.to_owned()),
    }
}

fn position_only(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let mut found = None;
    while let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) {
        let word = word.to_ascii_lowercase();
        match position(&word) {
            Some(value) if found.is_none() => found = Some(value),
            _ => return Outcome::Refused(format!("{name}: {word}")),
        }
    }
    match found {
        Some(value) => Outcome::Value(Property::ListStylePosition(value)),
        None => Outcome::Refused(name.to_owned()),
    }
}
