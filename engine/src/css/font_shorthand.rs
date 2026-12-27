use super::contracts::{DeclaredLineHeight, FontShorthand, Property};
use super::declarations::{Outcome, parse_font_size, parse_font_weight, parse_line_height};
use crate::contracts::{FontStyle, FontWeight};

const SYSTEM_FONTS: [&str; 6] = [
    "caption",
    "icon",
    "menu",
    "message-box",
    "small-caption",
    "status-bar",
];

enum Stop {
    Malformed,
}

impl Stop {
    fn into_outcome(self) -> Outcome {
        match self {
            Self::Malformed => Outcome::Malformed,
        }
    }
}

#[derive(Default)]
struct Leading {
    style: Option<FontStyle>,
    weight: Option<FontWeight>,

    variant: Option<String>,
    stretch: Option<String>,

    angle: bool,
}

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    (name == "font").then(|| parse(parser))
}

fn parse(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let start = parser.state();
    if let Ok(word) = parser.expect_ident().map(|word| word.to_ascii_lowercase()) {
        let alone = matches!(parser.next(), Err(_) | Ok(cssparser::Token::Delim('!')));
        if alone {
            if SYSTEM_FONTS.contains(&word.as_str()) {
                return Outcome::Refused(format!("font: {word}"));
            }
            if matches!(
                word.as_str(),
                "inherit" | "initial" | "unset" | "revert" | "revert-layer"
            ) {
                return Outcome::Refused(format!("font: {word}"));
            }
        }
    }
    parser.reset(&start);
    let leading = match leading(parser) {
        Ok(leading) => leading,
        Err(stop) => return stop.into_outcome(),
    };
    let Ok(size) = parse_font_size(parser) else {
        return Outcome::Malformed;
    };
    let line_height = if parser.try_parse(|p| p.expect_delim('/')).is_ok() {
        match parse_line_height(parser) {
            Ok(spacing) => spacing,
            Err(()) => return Outcome::Malformed,
        }
    } else {
        DeclaredLineHeight::Factor(super::contracts::NORMAL_LINE_HEIGHT)
    };
    let Outcome::Value(Property::FontFamily { names, fallback }) =
        super::font_family::parse(parser)
    else {
        return Outcome::Malformed;
    };
    let property = Property::Font(FontShorthand {
        style: leading.style.unwrap_or(FontStyle::Normal),
        weight: leading.weight.unwrap_or(FontWeight::Normal),
        size,
        line_height,
        names,
        fallback,
        caps: if leading.variant.as_deref() == Some("small-caps") {
            crate::contracts::FontCaps::Small
        } else {
            crate::contracts::FontCaps::Normal
        },
    });
    let ignored: Vec<&str> = leading
        .stretch
        .iter()
        .map(String::as_str)
        .chain(leading.angle.then_some("oblique angle"))
        .collect();
    if ignored.is_empty() {
        Outcome::Value(property)
    } else {
        Outcome::Translated {
            property,
            what: format!(
                "font: {} (applied without it; not drawn in this version)",
                ignored.join(", ")
            ),
        }
    }
}

#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "foreign token enum; every other token cannot begin or continue the leading keywords"
)]
fn leading(parser: &mut cssparser::Parser<'_, '_>) -> Result<Leading, Stop> {
    let mut found = Leading::default();
    loop {
        let before = parser.state();
        let token = parser.next().map_err(|_| Stop::Malformed)?.clone();
        let ident = match token {
            cssparser::Token::Ident(ident) => ident.to_ascii_lowercase(),

            cssparser::Token::Number { .. } => {
                parser.reset(&before);
                let weight = parse_font_weight(parser).map_err(|()| Stop::Malformed)?;
                if found.weight.replace(weight).is_some() {
                    return Err(Stop::Malformed);
                }
                continue;
            }

            cssparser::Token::Dimension { .. } | cssparser::Token::Percentage { .. } => {
                parser.reset(&before);
                return Ok(found);
            }

            cssparser::Token::Function(name) if super::calc::function(&name).is_some() => {
                parser.reset(&before);
                return Ok(found);
            }
            _ => return Err(Stop::Malformed),
        };
        match ident.as_str() {
            "normal" => {}
            "italic" => take(&mut found.style, FontStyle::Italic)?,
            "oblique" => {
                take(&mut found.style, FontStyle::Italic)?;

                let angle = parser.try_parse(|p| match p.next()? {
                    cssparser::Token::Dimension { unit, .. }
                        if matches!(
                            unit.to_ascii_lowercase().as_str(),
                            "deg" | "grad" | "rad" | "turn"
                        ) =>
                    {
                        Ok(())
                    }
                    _ => Err(p.new_custom_error::<(), ()>(())),
                });
                found.angle |= angle.is_ok();
            }
            "bold" | "bolder" => take(&mut found.weight, FontWeight::Bold)?,
            "small-caps" => take(&mut found.variant, ident)?,
            "ultra-condensed" | "extra-condensed" | "condensed" | "semi-condensed"
            | "semi-expanded" | "expanded" | "extra-expanded" | "ultra-expanded" => {
                take(&mut found.stretch, ident)?;
            }
            "lighter" => take(&mut found.weight, FontWeight::Normal)?,

            "xx-small" | "x-small" | "small" | "medium" | "large" | "x-large" | "xx-large"
            | "xxx-large" | "smaller" | "larger" => {
                parser.reset(&before);
                return Ok(found);
            }

            _ => return Err(Stop::Malformed),
        }
    }
}

fn take<T>(slot: &mut Option<T>, value: T) -> Result<(), Stop> {
    if slot.replace(value).is_some() {
        Err(Stop::Malformed)
    } else {
        Ok(())
    }
}
