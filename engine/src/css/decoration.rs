use super::border::{self, Colour, SpecifiedColour};
use super::contracts::{DECORATION_NAMING, DecorationThickness, DecorationValue, Property};
use super::declarations::{Outcome, parse_length_value};
use crate::contracts::{DecorationLines, DecorationStyle, VerticalAlign};

const FROM_FONT: &str =
    "text-decoration-thickness: from-font is drawn at the engine's default thickness";

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    match name {
        "text-decoration" => Some(shorthand(name, parser)),
        "text-decoration-line" => Some(lines(name, parser)),
        "text-decoration-color" => Some(colour(parser)),
        "text-decoration-thickness" => Some(thickness(name, parser)),
        "text-decoration-style" => Some(style(name, parser)),
        "vertical-align" => Some(align(name, parser)),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Line {
    Underline,
    Overline,
    Strikethrough,
    Nothing,
}

enum Part {
    Line(Line),

    Style(DecorationStyle),
    Thickness(DecorationThickness),
    FromFont,
    Colour(SpecifiedColour),

    Refused(String),
}

enum Stop {
    Malformed,
    Refused(String),
}

impl Stop {
    fn outcome(self) -> Outcome {
        match self {
            Self::Malformed => Outcome::Malformed,
            Self::Refused(what) => Outcome::Refused(what),
        }
    }
}

#[derive(Default)]
struct Parts {
    lines: DecorationLines,
    none: bool,
    style: Option<DecorationStyle>,
    colour: Option<SpecifiedColour>,
    thickness: Option<DecorationThickness>,
    from_font: bool,
    read: usize,
}

impl Parts {
    fn take(&mut self, part: Part) -> Result<(), Stop> {
        self.read += 1;
        let fresh = match part {
            Part::Line(Line::Nothing) => {
                let fresh = !self.none && !self.has_line();
                self.none = true;
                fresh
            }
            Part::Line(Line::Underline) => {
                !self.none && !std::mem::replace(&mut self.lines.underline, true)
            }
            Part::Line(Line::Overline) => {
                !self.none && !std::mem::replace(&mut self.lines.overline, true)
            }
            Part::Line(Line::Strikethrough) => {
                !self.none && !std::mem::replace(&mut self.lines.line_through, true)
            }
            Part::Style(style) => {
                let fresh = self.style.is_none();
                self.style = Some(style);
                fresh
            }
            Part::Colour(colour) => {
                let fresh = self.colour.is_none();
                self.colour = Some(colour);
                fresh
            }
            Part::Thickness(thickness) => {
                let fresh = self.thickness.is_none();
                self.thickness = Some(thickness);
                fresh
            }
            Part::FromFont => {
                let fresh = self.thickness.is_none();
                self.thickness = Some(DecorationThickness::Auto);
                self.from_font = true;
                fresh
            }
            Part::Refused(what) => return Err(Stop::Refused(what)),
        };
        if fresh { Ok(()) } else { Err(Stop::Malformed) }
    }

    fn has_line(&self) -> bool {
        self.lines.underline || self.lines.overline || self.lines.line_through
    }

    fn finish(self, name: &str) -> Outcome {
        if self.read == 0 {
            return Outcome::Refused(name.to_owned());
        }
        let property = Property::TextDecoration(DecorationValue {
            lines: self.lines,
            colour: self.colour,
            thickness: self.thickness,
            style: self.style.unwrap_or_default(),
        });
        if self.from_font {
            Outcome::Translated {
                property,
                what: FROM_FONT.to_owned(),
            }
        } else {
            Outcome::Value(property)
        }
    }
}

fn shorthand(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let mut parts = Parts::default();
    while !parser.is_exhausted() {
        let stopped = next_part(name, parser).and_then(|part| parts.take(part));
        if let Err(stop) = stopped {
            return stop.outcome();
        }
    }
    parts.finish(name)
}

fn next_part(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Result<Part, Stop> {
    if let Ok(part) = parser.try_parse(keyword) {
        return Ok(part);
    }
    if let Ok(length) = parser.try_parse(parse_length_value) {
        if length.is_negative() {
            return Err(Stop::Malformed);
        }
        return Ok(Part::Thickness(DecorationThickness::Length(length)));
    }
    if parser
        .try_parse(cssparser::Parser::expect_percentage)
        .is_ok()
    {
        return Ok(Part::Refused(format!("{name}: percentage")));
    }
    match border::colour(parser, DECORATION_NAMING) {
        Colour::Used(specified) => Ok(Part::Colour(specified)),
        Colour::Refused(what) => Ok(Part::Refused(what)),
        Colour::Malformed => Err(Stop::Malformed),
    }
}

fn keyword(parser: &mut cssparser::Parser<'_, '_>) -> Result<Part, ()> {
    let word = parser
        .expect_ident_cloned()
        .map_err(|_| ())?
        .to_ascii_lowercase();
    Ok(match word.as_str() {
        "underline" => Part::Line(Line::Underline),
        "overline" => Part::Line(Line::Overline),
        "line-through" => Part::Line(Line::Strikethrough),
        "none" => Part::Line(Line::Nothing),
        "solid" => Part::Style(DecorationStyle::Solid),
        "double" => Part::Style(DecorationStyle::Double),
        "dotted" => Part::Style(DecorationStyle::Dotted),
        "dashed" => Part::Style(DecorationStyle::Dashed),
        "wavy" => Part::Style(DecorationStyle::Wavy),
        "auto" => Part::Thickness(DecorationThickness::Auto),
        "from-font" => Part::FromFont,
        _ => return Err(()),
    })
}

fn lines(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let mut parts = Parts::default();
    while !parser.is_exhausted() {
        let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) else {
            return Outcome::Refused(name.to_owned());
        };
        let line = match word.to_ascii_lowercase().as_str() {
            "underline" => Line::Underline,
            "overline" => Line::Overline,
            "line-through" => Line::Strikethrough,
            "none" => Line::Nothing,
            other => return Outcome::Refused(format!("{name}: {other}")),
        };
        if let Err(stop) = parts.take(Part::Line(line)) {
            return stop.outcome();
        }
    }
    if parts.read == 0 {
        return Outcome::Refused(name.to_owned());
    }
    Outcome::Value(Property::TextLines(parts.lines))
}

fn colour(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    match border::colour(parser, DECORATION_NAMING) {
        Colour::Used(specified) => Outcome::Value(Property::TextDecorationColour(specified)),
        Colour::Refused(what) => Outcome::Refused(what),
        Colour::Malformed => Outcome::Malformed,
    }
}

fn thickness(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    match next_part(name, parser) {
        Ok(Part::Thickness(value)) => Outcome::Value(Property::TextDecorationThickness(value)),
        Ok(Part::FromFont) => Outcome::Translated {
            property: Property::TextDecorationThickness(DecorationThickness::Auto),
            what: FROM_FONT.to_owned(),
        },
        Ok(Part::Refused(what)) => Outcome::Refused(what),
        Ok(Part::Line(_) | Part::Style(_) | Part::Colour(_)) => Outcome::Malformed,
        Err(stop) => stop.outcome(),
    }
}

fn style(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) else {
        return Outcome::Refused(name.to_owned());
    };
    let drawn = match word.to_ascii_lowercase().as_str() {
        "solid" => DecorationStyle::Solid,
        "double" => DecorationStyle::Double,
        "dotted" => DecorationStyle::Dotted,
        "dashed" => DecorationStyle::Dashed,
        "wavy" => DecorationStyle::Wavy,
        other => return Outcome::Refused(format!("{name}: {other}")),
    };
    Outcome::Value(Property::TextDecorationStyle(drawn))
}

fn align(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    if let Ok(percentage) = parser.try_parse(cssparser::Parser::expect_percentage) {
        if !percentage.is_finite() || percentage.abs() > 100.0 {
            return Outcome::Refused(format!("{name}: a percentage beyond 10000%"));
        }
        return Outcome::Value(Property::VerticalAlign(VerticalAlign::RaisePercent(
            percentage,
        )));
    }
    if let Ok(spacing) = parser.try_parse(super::declarations::parse_length_value) {
        return Outcome::Value(Property::VerticalAlign(VerticalAlign::Raise(spacing)));
    }
    let Ok(word) = parser.try_parse(cssparser::Parser::expect_ident_cloned) else {
        return Outcome::Refused(name.to_owned());
    };
    let value = match word.to_ascii_lowercase().as_str() {
        "baseline" => VerticalAlign::Baseline,
        "sub" => VerticalAlign::Sub,
        "super" => VerticalAlign::Super,
        "top" => VerticalAlign::Top,
        "middle" => VerticalAlign::Middle,
        "bottom" => VerticalAlign::Bottom,
        other => return Outcome::Refused(format!("{name}: {other}")),
    };
    Outcome::Value(Property::VerticalAlign(value))
}
