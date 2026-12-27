use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::WhiteSpace;

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "white-space" {
        return None;
    }
    let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) else {
        return Some(Outcome::Malformed);
    };
    let value = match word.to_ascii_lowercase().as_str() {
        "normal" => WhiteSpace::Normal,
        "nowrap" => WhiteSpace::Nowrap,
        "pre" => WhiteSpace::Pre,
        "pre-wrap" => WhiteSpace::PreWrap,
        "pre-line" => WhiteSpace::PreLine,

        "break-spaces" => {
            return Some(Outcome::Translated {
                property: Property::WhiteSpace(WhiteSpace::PreWrap),
                what: "white-space: break-spaces is set as pre-wrap, so spaces at a line end hang instead of taking room".to_owned(),
            });
        }
        other => return Some(Outcome::Refused(format!("{name}: {other}"))),
    };
    Some(Outcome::Value(Property::WhiteSpace(value)))
}
