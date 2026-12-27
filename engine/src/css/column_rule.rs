use super::border::{self, Colour, Naming, SpecifiedColour};
use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::{RuleStyle, Spacing};

pub(crate) const MEDIUM_WIDTH: Spacing = Spacing::points(3.0);

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct RuleUpdate {
    pub(crate) width: Option<Spacing>,
    pub(crate) style: Option<RuleStyle>,
    pub(crate) colour: Option<SpecifiedColour>,
}

impl RuleUpdate {
    const INITIAL: Self = Self {
        width: Some(MEDIUM_WIDTH),
        style: Some(RuleStyle::None),
        colour: Some(SpecifiedColour::CurrentColor),
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RuleDeclaration {
    Update(RuleUpdate),
    Inherit(RuleMask),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RuleMask {
    pub(crate) width: bool,
    pub(crate) style: bool,
    pub(crate) colour: bool,
}

impl RuleMask {
    fn of(name: &str) -> Self {
        Self {
            width: matches!(name, "column-rule" | "column-rule-width"),
            style: matches!(name, "column-rule" | "column-rule-style"),
            colour: matches!(name, "column-rule" | "column-rule-color"),
        }
    }
}

const NAMING: Naming = Naming {
    value: "column-rule colour",
    keyword: "column-rule",
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    ColumnRule,
    Outline,
}

impl Family {
    fn of(name: &str) -> Option<Self> {
        match name {
            "column-rule" | "column-rule-width" | "column-rule-style" | "column-rule-color" => {
                Some(Self::ColumnRule)
            }
            "outline" | "outline-width" | "outline-style" | "outline-color" => Some(Self::Outline),
            _ => None,
        }
    }

    fn naming(self) -> Naming {
        match self {
            Self::ColumnRule => NAMING,
            Self::Outline => OUTLINE_NAMING,
        }
    }

    fn property(self, update: RuleUpdate) -> Property {
        match self {
            Self::ColumnRule => Property::ColumnRule(RuleDeclaration::Update(update)),
            Self::Outline => Property::Outline(update),
        }
    }
}

const OUTLINE_NAMING: Naming = Naming {
    value: "outline colour",
    keyword: "outline",
};

enum Style {
    Used(RuleStyle),
    AsSolid(String),
    Refused(String),
    Malformed,
}

fn style(parser: &mut cssparser::Parser<'_, '_>, family: Family) -> Style {
    let Ok(keyword) = parser.try_parse(|p| p.expect_ident().map(|i| i.to_ascii_lowercase())) else {
        return Style::Malformed;
    };
    if family == Family::Outline {
        return outline_style(&keyword);
    }
    match keyword.as_str() {
        "solid" => Style::Used(RuleStyle::Solid),
        "double" => Style::Used(RuleStyle::Double),
        "none" | "hidden" => Style::Used(RuleStyle::None),

        "dashed" | "dotted" => {
            Style::AsSolid(format!("column-rule-style: {keyword} drawn as solid"))
        }

        "groove" | "ridge" | "inset" | "outset" => {
            Style::Refused(format!("column-rule-style: {keyword}"))
        }
        _ => Style::Malformed,
    }
}

fn outline_style(keyword: &str) -> Style {
    match keyword {
        "solid" => Style::Used(RuleStyle::Solid),
        "none" => Style::Used(RuleStyle::None),
        "double" | "dashed" | "dotted" | "auto" => {
            Style::AsSolid(format!("outline-style: {keyword} drawn as solid"))
        }
        "groove" | "ridge" | "inset" | "outset" => {
            Style::Refused(format!("outline-style: {keyword}"))
        }
        _ => Style::Malformed,
    }
}

fn colour_of(parser: &mut cssparser::Parser<'_, '_>, family: Family) -> (Colour, Option<String>) {
    if family == Family::Outline
        && parser
            .try_parse(|p| p.expect_ident_matching("invert"))
            .is_ok()
    {
        return (
            Colour::Used(SpecifiedColour::CurrentColor),
            Some("outline-color: invert drawn as the current colour".to_owned()),
        );
    }
    (border::colour(parser, family.naming()), None)
}

fn wide_keyword(parser: &mut cssparser::Parser<'_, '_>) -> Option<String> {
    let before = parser.state();
    let found = parser
        .expect_ident()
        .ok()
        .map(|ident| ident.to_ascii_lowercase())
        .filter(|name| {
            matches!(
                name.as_str(),
                "inherit" | "initial" | "unset" | "revert" | "revert-layer"
            )
        })
        .filter(|_| parser.is_exhausted() || border::stop_at_important(parser));
    if found.is_none() {
        parser.reset(&before);
    }
    found
}

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name == "outline-offset" {
        return Some(offset(parser));
    }
    let family = Family::of(name)?;
    if let Some(keyword) = wide_keyword(parser) {
        return Some(match keyword.as_str() {
            "inherit" if family == Family::Outline => Outcome::Refused(format!("{name}: inherit")),
            "inherit" => Outcome::Value(Property::ColumnRule(RuleDeclaration::Inherit(
                RuleMask::of(name),
            ))),
            "initial" | "unset" => Outcome::Value(family.property(initial_of(name))),
            _ => Outcome::Refused(format!("{name}: {keyword}")),
        });
    }
    let mut translated: Option<String> = None;
    let suffix = name.rsplit('-').next().unwrap_or_default();
    let single = name.contains('-') && name != "column-rule";
    let update = match (single, suffix) {
        (true, "width") => border::width(parser).map(|width| RuleUpdate {
            width: Some(width),
            ..RuleUpdate::default()
        }),
        (true, "style") => match style(parser, family) {
            Style::Used(used) => Some(RuleUpdate {
                style: Some(used),
                ..RuleUpdate::default()
            }),
            Style::AsSolid(what) => {
                translated = Some(what);
                Some(RuleUpdate {
                    style: Some(RuleStyle::Solid),
                    ..RuleUpdate::default()
                })
            }
            Style::Refused(what) => return Some(Outcome::Refused(what)),
            Style::Malformed => None,
        },
        (true, "color") => match colour_of(parser, family) {
            (Colour::Used(colour), said) => {
                translated = said;
                Some(RuleUpdate {
                    colour: Some(colour),
                    ..RuleUpdate::default()
                })
            }
            (Colour::Refused(what), _) => return Some(Outcome::Refused(what)),
            (Colour::Malformed, _) => None,
        },
        _ => match shorthand(parser, family) {
            Shorthand::Update { update, said } => {
                translated = said;
                Some(update)
            }
            Shorthand::Refused(what) => return Some(Outcome::Refused(what)),
            Shorthand::Malformed => None,
        },
    };
    let Some(update) = update else {
        return Some(Outcome::Malformed);
    };
    let property = family.property(update);
    Some(match translated {
        Some(what) => Outcome::Translated { property, what },
        None => Outcome::Value(property),
    })
}

fn offset(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    if let Some(keyword) = wide_keyword(parser) {
        return match keyword.as_str() {
            "initial" | "unset" => Outcome::Value(Property::OutlineOffset(Spacing::ZERO)),
            _ => Outcome::Refused(format!("outline-offset: {keyword}")),
        };
    }
    if parser
        .try_parse(cssparser::Parser::expect_percentage)
        .is_ok()
    {
        return Outcome::Refused("outline-offset: a percentage".to_owned());
    }
    parser
        .try_parse(super::declarations::parse_length_value)
        .map_or(Outcome::Malformed, |length| {
            Outcome::Value(Property::OutlineOffset(length))
        })
}

fn initial_of(name: &str) -> RuleUpdate {
    let all = RuleUpdate::INITIAL;
    match name.rsplit('-').next().unwrap_or_default() {
        "width" => RuleUpdate {
            width: all.width,
            ..RuleUpdate::default()
        },
        "style" => RuleUpdate {
            style: all.style,
            ..RuleUpdate::default()
        },
        "color" => RuleUpdate {
            colour: all.colour,
            ..RuleUpdate::default()
        },
        _ => all,
    }
}

enum Shorthand {
    Update {
        update: RuleUpdate,
        said: Option<String>,
    },
    Refused(String),
    Malformed,
}

fn shorthand(parser: &mut cssparser::Parser<'_, '_>, family: Family) -> Shorthand {
    let mut written = RuleUpdate::INITIAL;
    let mut said: Option<String> = None;
    let (mut saw_width, mut saw_style, mut saw_colour) = (false, false, false);
    while !parser.is_exhausted() {
        if border::stop_at_important(parser) {
            break;
        }
        if !saw_width && let Ok(width) = parser.try_parse(|p| border::width(p).ok_or(())) {
            written.width = Some(width);
            saw_width = true;
            continue;
        }
        if !saw_style {
            match parser.try_parse(|p| match style(p, family) {
                Style::Malformed => Err(()),
                kept @ (Style::Used(_) | Style::AsSolid(_) | Style::Refused(_)) => Ok(kept),
            }) {
                Ok(Style::Used(used)) => {
                    written.style = Some(used);
                    saw_style = true;
                    continue;
                }
                Ok(Style::AsSolid(what)) => {
                    written.style = Some(RuleStyle::Solid);
                    said = Some(what);
                    saw_style = true;
                    continue;
                }
                Ok(Style::Refused(what)) => return Shorthand::Refused(what),
                Ok(Style::Malformed) | Err(()) => {}
            }
        }
        if !saw_colour {
            match parser.try_parse(|p| match colour_of(p, family) {
                (Colour::Malformed, _) => Err(()),
                kept @ (Colour::Used(_) | Colour::Refused(_), _) => Ok(kept),
            }) {
                Ok((Colour::Used(colour), colour_said)) => {
                    written.colour = Some(colour);
                    saw_colour = true;
                    said = match (said, colour_said) {
                        (Some(style), Some(colour)) => Some(format!("{style}; {colour}")),
                        (one, other) => one.or(other),
                    };
                    continue;
                }
                Ok((Colour::Refused(what), _)) => return Shorthand::Refused(what),
                Ok((Colour::Malformed, _)) | Err(()) => {}
            }
        }
        return Shorthand::Malformed;
    }
    if saw_width || saw_style || saw_colour {
        Shorthand::Update {
            update: written,
            said,
        }
    } else {
        Shorthand::Malformed
    }
}
