use super::contracts::Property;
use super::declarations::{Outcome, parse_length_value};

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    let make: fn(Option<crate::contracts::Spacing>) -> Property = match name {
        "letter-spacing" => Property::LetterSpacing,
        "word-spacing" => Property::WordSpacing,
        _ => return None,
    };
    if let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) {
        return Some(match word.to_ascii_lowercase().as_str() {
            "normal" | "initial" => Outcome::Value(make(Some(crate::contracts::Spacing::ZERO))),

            "inherit" | "unset" => Outcome::Value(make(None)),
            _ => Outcome::Malformed,
        });
    }
    if parser
        .try_parse(cssparser::Parser::expect_percentage)
        .is_ok()
    {
        return Some(Outcome::Refused(format!("{name}: a percentage")));
    }
    Some(
        parser
            .try_parse(parse_length_value)
            .map_or(Outcome::Malformed, |spacing| {
                Outcome::Value(make(Some(spacing)))
            }),
    )
}
