use super::contracts::Property;
use super::declarations::{Outcome, parse_length_value};

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "text-indent" {
        return None;
    }
    if parser
        .try_parse(cssparser::Parser::expect_percentage)
        .is_ok()
    {
        return Some(Outcome::Refused(format!("{name}: a percentage")));
    }
    match parser.try_parse(parse_length_value) {
        Ok(spacing) if spacing.is_negative() => {
            Some(Outcome::Refused(format!("{name}: a negative length")))
        }
        Ok(spacing) => {
            if let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) {
                return Some(Outcome::Refused(format!("{name}: {word}")));
            }
            Some(Outcome::Value(Property::TextIndent(spacing)))
        }
        Err(_) => Some(Outcome::Malformed),
    }
}
