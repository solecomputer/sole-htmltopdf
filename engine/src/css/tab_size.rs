use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::TabSize;

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "tab-size" {
        return None;
    }
    let Ok(token) = parser.next().cloned() else {
        return Some(Outcome::Malformed);
    };

    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "foreign token enum; every other token is not a tab size"
    )]
    let outcome = match token {
        cssparser::Token::Number {
            int_value: Some(count),
            ..
        } if count >= 0 => match u32::try_from(count).ok().and_then(TabSize::try_new) {
            Some(size) if parser.is_exhausted() => Outcome::Value(Property::TabSize(size)),
            Some(_) => Outcome::Malformed,
            None => Outcome::Refused(format!(
                "tab-size: {count} (past {} columns)",
                TabSize::MOST
            )),
        },
        cssparser::Token::Dimension { .. } => Outcome::Refused("tab-size: a length".to_owned()),
        cssparser::Token::Ident(word) => Outcome::Refused(format!("tab-size: {word}")),
        _ => Outcome::Malformed,
    };
    Some(outcome)
}
