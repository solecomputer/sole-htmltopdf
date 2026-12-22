use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::{BreakInside, PageBreak, PageSide};

pub(super) fn value_of(name: &str, keyword: Option<&str>) -> Option<Outcome> {
    match name {
        "break-inside" => return Some(inside(name, keyword, false)),
        "page-break-inside" => return Some(inside(name, keyword, true)),
        _ => {}
    }
    let (before, legacy) = match name {
        "break-before" => (true, false),
        "break-after" => (false, false),
        "page-break-before" => (true, true),
        "page-break-after" => (false, true),
        _ => return None,
    };
    let value = match keyword {
        Some("auto") => PageBreak::Auto,
        Some("avoid") => PageBreak::Avoid,
        Some("avoid-page") if !legacy => PageBreak::Avoid,
        Some("always") => PageBreak::Page,
        Some("page") if !legacy => PageBreak::Page,
        Some("left") => PageBreak::Sided(PageSide::Left),
        Some("right") => PageBreak::Sided(PageSide::Right),
        Some("recto") if !legacy => PageBreak::Sided(PageSide::Recto),
        Some("verso") if !legacy => PageBreak::Sided(PageSide::Verso),
        Some(other) => return Some(Outcome::Refused(format!("{name}: {other}"))),
        None => return Some(Outcome::Malformed),
    };
    Some(Outcome::Value(if before {
        Property::BreakBefore(value)
    } else {
        Property::BreakAfter(value)
    }))
}

pub(super) fn line_count(
    name: &str,
    parser: &mut cssparser::Parser<'_, '_>,
    property: fn(std::num::NonZeroUsize) -> Property,
) -> Outcome {
    let before = parser.state();
    if let Ok(keyword) = parser.expect_ident() {
        let keyword = keyword.to_ascii_lowercase();
        if matches!(
            keyword.as_str(),
            "inherit" | "initial" | "unset" | "revert" | "revert-layer"
        ) {
            return Outcome::Refused(format!("{name}: {keyword}"));
        }
    }
    parser.reset(&before);
    parser
        .expect_integer()
        .ok()
        .and_then(|count| usize::try_from(count).ok())
        .and_then(std::num::NonZeroUsize::new)
        .map_or(Outcome::Malformed, |count| Outcome::Value(property(count)))
}

fn inside(name: &str, keyword: Option<&str>, legacy: bool) -> Outcome {
    let value = match keyword {
        Some("auto") => BreakInside::Auto,
        Some("avoid") => BreakInside::Avoid,
        Some("avoid-page") if !legacy => BreakInside::Avoid,
        Some(other) => return Outcome::Refused(format!("{name}: {other}")),
        None => return Outcome::Malformed,
    };
    Outcome::Value(Property::BreakInside(value))
}
