use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::FontCaps;

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if !matches!(name, "font-variant" | "font-variant-caps") {
        return None;
    }
    let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) else {
        return Some(Outcome::Malformed);
    };
    let word = word.to_ascii_lowercase();
    Some(match word.as_str() {
        "normal" => Outcome::Value(Property::SmallCaps(FontCaps::Normal)),
        "small-caps" => Outcome::Value(Property::SmallCaps(FontCaps::Small)),
        _ => Outcome::Refused(format!("{name}: {word}")),
    })
}
