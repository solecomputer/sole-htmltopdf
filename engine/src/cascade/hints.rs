use super::{Declared, Node, css};
use crate::contracts::{BoxWidthRules, PresentationalHintRules};

const NOT_A_LEGACY_COLOUR: [&str; 6] = [
    "transparent",
    "currentcolor",
    "inherit",
    "initial",
    "unset",
    "revert",
];

const DEFAULT_FONT_STEP: i64 = 3;

const FIRST_FONT_STEP: i64 = 1;

const LAST_FONT_STEP: i64 = 7;

#[must_use]
pub(super) fn for_element(
    node: &Node,
    admitted: PresentationalHintRules,
    widths: BoxWidthRules,
) -> Vec<Declared> {
    if admitted == PresentationalHintRules::Refused {
        return Vec::new();
    }
    let mut hints: Vec<Declared> = [
        "color",
        "text",
        "size",
        "face",
        "bgcolor",
        "align",
        "valign",
        "nowrap",
        "cellspacing",
        "width",
        "height",
        "noshade",
    ]
    .into_iter()
    .filter_map(|name| declared_for(node, name, widths))
    .collect();
    hints.extend(cell_padding(node, widths));
    hints.extend(table_border(node, widths));
    hints.extend(body_margins(node, widths));
    hints.extend(link_colour(node, widths));
    hints.extend(hr_size(node, widths));
    hints
}

#[must_use]
pub(super) fn honours(node: &Node, name: &str, widths: BoxWidthRules) -> bool {
    if declared_for(node, name, widths).is_some() {
        return true;
    }

    if name == "height" && matches!(node.tag(), Some("td" | "th" | "table")) {
        return node
            .attr(name)
            .and_then(|raw| dimension_count(&raw))
            .is_some_and(|(count, _)| count == 0);
    }

    if let (Some("body"), Some(raw)) = (node.tag(), node.attr(name)) {
        match name {
            "link" | "vlink" | "alink" => return legacy_colour(&raw).is_some(),
            "topmargin" | "bottommargin" | "leftmargin" | "rightmargin" | "marginheight"
            | "marginwidth" => return whole_pixels(&raw).is_some(),
            _ => {}
        }
    }

    if name == "border" {
        return node.tag() == Some("table")
            && node.attr(name).and_then(|raw| whole_pixels(&raw)).is_some();
    }
    if name == "cellpadding" {
        return node.tag() == Some("table")
            && node.attr(name).and_then(|raw| whole_pixels(&raw)).is_some();
    }

    name == "size"
        && node.tag() == Some("hr")
        && match node.attr(name).and_then(|raw| whole_pixels(&raw)) {
            Some(size) => {
                size <= 1 || node.attr("color").is_some() || node.attr("noshade").is_some()
            }
            None => false,
        }
}

fn declared_for(node: &Node, name: &str, widths: BoxWidthRules) -> Option<Declared> {
    let value = node.attr(name)?;
    match (node.tag()?, name) {
        ("body" | "font" | "hr", "text" | "color") => colour("color", &value, widths),
        ("font", "size") => font_size(&value, widths),
        ("font", "face") => face(&value, widths),
        ("body" | "table" | "tr" | "td" | "th", "bgcolor") => {
            colour("background-color", &value, widths)
        }
        ("table" | "td" | "th", "width") => dimension("width", &value, widths),

        ("hr", "width") => {
            let (count, unit) = dimension_count(&value)?;
            parse_one(&format!("width: {count}{unit}"), widths)
        }

        ("hr", "noshade") => parse_one("border-top-style: solid", widths),

        ("td" | "th" | "table", "height") => dimension("height", &value, widths),
        ("table", "cellspacing") => {
            let pixels = whole_pixels(&value)?;
            parse_one(&format!("border-spacing: {pixels}px"), widths)
        }
        (
            "tr" | "td" | "th" | "div" | "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "caption",
            "align",
        ) => text_align(&value, widths),

        ("hr", "align") => match keyword_of(&value, &["left", "center", "right"])? {
            "left" => parse_one("margin: 0.5em 0", widths),
            "center" => parse_one("margin: 0.5em auto", widths),
            _ => parse_one("margin: 0.5em 0 0.5em auto", widths),
        },
        ("table", "align") => match keyword_of(&value, &["center", "right"])? {
            "center" => parse_one("margin: 0 auto", widths),
            _ => parse_one("margin: 0 0 0 auto", widths),
        },
        ("tr" | "td" | "th", "valign") => vertical_align(&value, widths),

        ("td" | "th", "nowrap") => parse_one("white-space: nowrap", widths),
        _ => None,
    }
}

fn body_margins(node: &Node, widths: BoxWidthRules) -> Vec<Declared> {
    if node.tag() != Some("body") {
        return Vec::new();
    }
    [
        ("marginheight", "margin-top"),
        ("marginheight", "margin-bottom"),
        ("marginwidth", "margin-left"),
        ("marginwidth", "margin-right"),
        ("topmargin", "margin-top"),
        ("bottommargin", "margin-bottom"),
        ("leftmargin", "margin-left"),
        ("rightmargin", "margin-right"),
    ]
    .into_iter()
    .filter_map(|(name, property)| {
        let pixels = whole_pixels(&node.attr(name)?)?;
        parse_one(&format!("{property}: {pixels}px"), widths)
    })
    .collect()
}

fn link_colour(node: &Node, widths: BoxWidthRules) -> Option<Declared> {
    if node.tag() != Some("a") || node.attr("href").is_none() {
        return None;
    }
    let mut ancestor = node.parent_node();
    while let Some(current) = ancestor {
        if current.tag() == Some("body") {
            return colour("color", &current.attr("link")?, widths);
        }
        ancestor = current.parent_node();
    }
    None
}

fn table_frame(table: &Node) -> Option<u32> {
    whole_pixels(&table.attr("border")?).filter(|pixels| *pixels > 0)
}

fn table_border(node: &Node, widths: BoxWidthRules) -> Vec<Declared> {
    let frame = match node.tag() {
        Some("table") => table_frame(node),
        Some("td" | "th") => {
            let mut ancestor = node.parent_node();
            let mut found = None;
            while let Some(current) = ancestor {
                if current.tag() == Some("table") {
                    found = table_frame(&current).map(|_| 1);
                    break;
                }
                ancestor = current.parent_node();
            }
            found
        }
        _ => None,
    };
    frame
        .and_then(|pixels| parse_one(&format!("border: {pixels}px solid #808080"), widths))
        .into_iter()
        .collect()
}

#[must_use]
pub(super) fn drawn_differently(node: &Node, name: &str) -> Option<&'static str> {
    (name == "border" && node.tag() == Some("table") && table_frame(node).is_some())
        .then_some("table border attribute: the frames are drawn solid and grey, where HTML draws them outset and inset")
}

fn cell_padding(node: &Node, widths: BoxWidthRules) -> Option<Declared> {
    if !matches!(node.tag()?, "td" | "th") {
        return None;
    }
    let mut ancestor = node.parent_node();
    while let Some(current) = ancestor {
        if current.tag() == Some("table") {
            let pixels = whole_pixels(&current.attr("cellpadding")?)?;
            return parse_one(&format!("padding: {pixels}px"), widths);
        }
        ancestor = current.parent_node();
    }
    None
}

fn dimension(property: &str, raw: &str, widths: BoxWidthRules) -> Option<Declared> {
    let (count, unit) = dimension_count(raw)?;
    if count == 0 {
        return None;
    }
    parse_one(&format!("{property}: {count}{unit}"), widths)
}

fn dimension_count(raw: &str) -> Option<(u32, &'static str)> {
    let value = raw.trim_matches(|c: char| c.is_ascii_whitespace());
    let (digits, unit) = match value.strip_suffix('%') {
        Some(percent) => (percent, "%"),
        None => (value, "px"),
    };
    Some((whole_pixels(digits)?, unit))
}

fn hr_size(node: &Node, widths: BoxWidthRules) -> Vec<Declared> {
    if node.tag() != Some("hr") {
        return Vec::new();
    }
    let Some(size) = node.attr("size").and_then(|raw| whole_pixels(&raw)) else {
        return Vec::new();
    };
    let sources = if node.attr("color").is_some() || node.attr("noshade").is_some() {
        vec![format!("border-width: {}", half_pixels(size))]
    } else if size == 1 {
        vec!["border-bottom-width: 0px".to_owned()]
    } else {
        Vec::new()
    };
    sources
        .iter()
        .flat_map(|source| css::parse_declarations(source, widths).declarations)
        .collect()
}

fn half_pixels(size: u32) -> String {
    if size.is_multiple_of(2) {
        format!("{}px", size / 2)
    } else {
        format!("{}.5px", size / 2)
    }
}

fn whole_pixels(raw: &str) -> Option<u32> {
    let value = raw.trim_matches(|c: char| c.is_ascii_whitespace());
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value
        .parse::<u32>()
        .ok()
        .filter(|pixels| *pixels <= MAX_TABLE_PIXELS)
}

const MAX_TABLE_PIXELS: u32 = 1000;

fn parse_one(source: &str, widths: BoxWidthRules) -> Option<Declared> {
    css::parse_declarations(source, widths)
        .declarations
        .into_iter()
        .next()
}

fn colour(property: &str, raw: &str, widths: BoxWidthRules) -> Option<Declared> {
    let text = legacy_colour(raw)?;
    parse_one(&format!("{property}: {text}"), widths)
}

fn legacy_colour(raw: &str) -> Option<String> {
    let value = raw.trim_matches(|c: char| c.is_ascii_whitespace());
    if value.is_empty()
        || NOT_A_LEGACY_COLOUR
            .iter()
            .any(|keyword| value.eq_ignore_ascii_case(keyword))
    {
        return None;
    }
    if value.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Some(value.to_owned());
    }
    let (hashed, digits) = match value.strip_prefix('#') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let hex = digits.bytes().all(|byte| byte.is_ascii_hexdigit());

    let well_formed = hex && (digits.len() == 6 || (hashed && digits.len() == 3));
    well_formed.then(|| format!("#{digits}"))
}

fn legacy_font_step(raw: &str) -> Option<i64> {
    let value = raw.trim_matches(|c: char| c.is_ascii_whitespace());
    let (relative, digits) = if let Some(rest) = value.strip_prefix('+') {
        (Some(1_i64), rest)
    } else if let Some(rest) = value.strip_prefix('-') {
        (Some(-1_i64), rest)
    } else {
        (None, value)
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let magnitude = digits.parse::<i64>().unwrap_or(i64::MAX);
    let step = match relative {
        Some(sign) => DEFAULT_FONT_STEP.saturating_add(sign.saturating_mul(magnitude)),
        None => magnitude,
    };
    Some(step.clamp(FIRST_FONT_STEP, LAST_FONT_STEP))
}

fn step_pixels(step: i64) -> &'static str {
    match step {
        1 => "10px",
        2 => "13px",
        3 => "16px",
        4 => "18px",
        5 => "24px",
        6 => "32px",
        _ => "48px",
    }
}

fn text_align(raw: &str, widths: BoxWidthRules) -> Option<Declared> {
    let keyword = keyword_of(raw, &["left", "right", "center", "justify"])?;
    parse_one(&format!("text-align: {keyword}"), widths)
}

fn vertical_align(raw: &str, widths: BoxWidthRules) -> Option<Declared> {
    let keyword = keyword_of(raw, &["top", "middle", "bottom", "baseline"])?;
    parse_one(&format!("vertical-align: {keyword}"), widths)
}

fn keyword_of(raw: &str, keywords: &[&'static str]) -> Option<&'static str> {
    let value = raw.trim_matches(|c: char| c.is_ascii_whitespace());
    keywords
        .iter()
        .copied()
        .find(|keyword| value.eq_ignore_ascii_case(keyword))
}

fn font_size(raw: &str, widths: BoxWidthRules) -> Option<Declared> {
    let step = legacy_font_step(raw)?;
    parse_one(&format!("font-size: {}", step_pixels(step)), widths)
}

fn face(raw: &str, widths: BoxWidthRules) -> Option<Declared> {
    let value = raw.trim();
    let names_a_family = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | ',' | '-' | '_' | '\'' | '"'));
    if !names_a_family {
        return None;
    }
    parse_one(&format!("font-family: {value}"), widths)
}

pub(super) fn honoured_hint(node: &std::rc::Rc<Node>, name: &str) -> bool {
    node.attr(name).is_none_or(|raw| parse_hint(&raw).is_some())
}

fn parse_hint(raw: &str) -> Option<f32> {
    let digits = raw.trim();
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    digits.parse::<u16>().ok().map(f32::from)
}

pub(super) fn read_image_request(
    node: &crate::dom::Node,
) -> Option<crate::contracts::ImageRequest> {
    if node.tag().is_none_or(|tag| tag != "img") {
        return None;
    }
    let hint = |name: &str| -> Option<f32> { parse_hint(&node.attr(name)?) };
    Some(crate::contracts::ImageRequest {
        source: node.attr("src").unwrap_or_default(),
        alt: node.attr("alt"),
        width: hint("width"),
        height: hint("height"),
    })
}
