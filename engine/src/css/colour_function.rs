use crate::contracts::Rgb;

pub(super) enum Function {
    Opaque(Rgb),

    Translucent(Rgb, f32),

    Unsupported,

    Malformed,
}

#[derive(Clone, Copy)]
enum Fault {
    Unsupported,
    Malformed,
}

#[derive(Clone, Copy)]
enum Model {
    Rgb,
    Hsl,
    Hwb,
}

#[derive(Clone, Copy)]
enum Component {
    Number(f32),
    Percentage(f32),

    Degrees(f32),
}

const DEGREES_PER_TURN: f32 = 360.0;

const CHANNEL_MAX: f32 = 255.0;

pub(super) fn parse(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Function> {
    let model = match name {
        "rgb" | "rgba" => Model::Rgb,
        "hsl" | "hsla" => Model::Hsl,
        "hwb" => Model::Hwb,
        _ => return None,
    };
    let inside = parser
        .parse_nested_block(|block| Ok::<_, cssparser::ParseError<'_, ()>>(inside(block, model)));
    Some(inside.unwrap_or(Function::Malformed))
}

fn inside(parser: &mut cssparser::Parser<'_, '_>, model: Model) -> Function {
    let read = read(parser, model);

    while parser.next().is_ok() {}
    match read {
        Ok(function) => function,
        Err(Fault::Unsupported) => Function::Unsupported,
        Err(Fault::Malformed) => Function::Malformed,
    }
}

#[must_use = "report malformed and unsupported colours separately"]
fn read(parser: &mut cssparser::Parser<'_, '_>, model: Model) -> Result<Function, Fault> {
    let first = component(parser, model)?;
    let commas = parser.try_parse(cssparser::Parser::expect_comma).is_ok();
    if commas && matches!(model, Model::Hwb) {
        return Err(Fault::Malformed);
    }
    let second = component(parser, model)?;
    if commas {
        parser.expect_comma().map_err(|_| Fault::Malformed)?;
    }
    let third = component(parser, model)?;
    let alpha_marked = if commas {
        parser.try_parse(cssparser::Parser::expect_comma).is_ok()
    } else {
        parser.try_parse(|p| p.expect_delim('/')).is_ok()
    };
    let alpha = if alpha_marked {
        component(parser, model)?
    } else {
        Component::Number(1.0)
    };
    if !parser.is_exhausted() {
        return Err(Fault::Malformed);
    }
    let fraction = match alpha {
        Component::Number(value) => value.clamp(0.0, 1.0),
        Component::Percentage(percent) => (percent / 100.0).clamp(0.0, 1.0),
        Component::Degrees(_) => return Err(Fault::Malformed),
    };
    let opaque = fraction >= 1.0;

    let rgb = match model {
        Model::Rgb => rgb(first, second, third, commas),
        Model::Hsl => hsl(first, second, third, commas),
        Model::Hwb => hwb(first, second, third),
    }
    .ok_or(Fault::Malformed)?;
    Ok(if opaque {
        Function::Opaque(rgb)
    } else {
        Function::Translucent(rgb, fraction)
    })
}

pub(super) fn nothing_but_important_left(parser: &mut cssparser::Parser<'_, '_>) -> bool {
    let start = parser.state();
    let rest = parser.try_parse(|p| {
        if !p.is_exhausted() {
            p.expect_delim('!').map_err(|_| ())?;
            p.expect_ident_matching("important").map_err(|_| ())?;
        }
        Ok::<(), ()>(())
    });
    let only = rest.is_ok() && parser.is_exhausted();
    parser.reset(&start);
    only
}

pub(super) fn hex_with_alpha(hex: &str) -> Option<(Rgb, f32)> {
    let digit = |c: char| c.to_digit(16);
    let digits: Vec<u32> = hex.chars().map(digit).collect::<Option<_>>()?;
    let (channels, alpha): (Vec<u32>, u32) = match digits.as_slice() {
        [r, g, b, a] => (vec![r * 17, g * 17, b * 17], a * 17),
        [r1, r2, g1, g2, b1, b2, a1, a2] => {
            (vec![r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2], a1 * 16 + a2)
        }
        _ => return None,
    };
    let byte = |index: usize| u8::try_from(*channels.get(index)?).ok();
    let rgb = Rgb::from_bytes(byte(0)?, byte(1)?, byte(2)?);
    Some((rgb, f32::from(u8::try_from(alpha).ok()?) / 255.0))
}

pub(super) fn translucent(parser: &mut cssparser::Parser<'_, '_>) -> Result<(Rgb, f32), ()> {
    translucent_with(parser, true)
}

pub(super) fn translucent_member(parser: &mut cssparser::Parser<'_, '_>) -> Result<(Rgb, f32), ()> {
    translucent_with(parser, false)
}

fn translucent_with(parser: &mut cssparser::Parser<'_, '_>, alone: bool) -> Result<(Rgb, f32), ()> {
    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "foreign token enum; every other token is not a colour"
    )]
    parser.try_parse(|p| {
        let name = match p.next().map_err(|_| ())?.clone() {
            cssparser::Token::Function(name) => name,

            cssparser::Token::IDHash(hex) | cssparser::Token::Hash(hex) => {
                return match hex_with_alpha(&hex) {
                    Some(found) if found.1 < 1.0 && (!alone || nothing_but_important_left(p)) => {
                        Ok(found)
                    }
                    Some(_) | None => Err(()),
                };
            }
            _ => return Err(()),
        };
        match parse(&name.to_ascii_lowercase(), p) {
            Some(Function::Translucent(rgb, alpha)) if !alone || nothing_but_important_left(p) => {
                Ok((rgb, alpha))
            }
            Some(
                Function::Translucent(..)
                | Function::Opaque(_)
                | Function::Unsupported
                | Function::Malformed,
            )
            | None => Err(()),
        }
    })
}

#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "foreign token enum; every other token is not a colour component"
)]
#[must_use = "a faulty component invalidates its colour"]
fn component(parser: &mut cssparser::Parser<'_, '_>, model: Model) -> Result<Component, Fault> {
    match parser.next().map_err(|_| Fault::Malformed)?.clone() {
        cssparser::Token::Number { value, .. } => Ok(Component::Number(value)),
        cssparser::Token::Percentage { unit_value, .. } => {
            Ok(Component::Percentage(unit_value * 100.0))
        }
        cssparser::Token::Dimension { value, unit, .. } => {
            let degrees = match unit.to_ascii_lowercase().as_str() {
                "deg" => value,
                "grad" => value * 0.9,
                "rad" => value.to_degrees(),
                "turn" => value * DEGREES_PER_TURN,
                _ => return Err(Fault::Malformed),
            };
            Ok(Component::Degrees(degrees))
        }

        cssparser::Token::Ident(word)
            if matches!(model, Model::Hwb) && word.eq_ignore_ascii_case("none") =>
        {
            Ok(Component::Number(0.0))
        }
        cssparser::Token::Ident(_) | cssparser::Token::Function(_) => Err(Fault::Unsupported),
        _ => Err(Fault::Malformed),
    }
}

fn rgb(red: Component, green: Component, blue: Component, same_kind: bool) -> Option<Rgb> {
    let channel = |part: Component| match part {
        Component::Number(value) => Some((value, false)),
        Component::Percentage(percent) => Some((percent / 100.0 * CHANNEL_MAX, true)),
        Component::Degrees(_) => None,
    };
    let ((red, a), (green, b), (blue, c)) = (channel(red)?, channel(green)?, channel(blue)?);
    if same_kind && !(a == b && b == c) {
        return None;
    }
    byte_colour(red, green, blue)
}

fn hsl(
    hue: Component,
    saturation: Component,
    lightness: Component,
    percentages_only: bool,
) -> Option<Rgb> {
    let fraction = |part: Component| match part {
        Component::Percentage(value) => Some(value.clamp(0.0, 100.0) / 100.0),
        Component::Number(value) if !percentages_only => Some(value.clamp(0.0, 100.0) / 100.0),
        Component::Number(_) | Component::Degrees(_) => None,
    };
    let (saturation, lightness) = (fraction(saturation)?, fraction(lightness)?);
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let offset = lightness - chroma / 2.0;
    hue_colour(hue, chroma, offset)
}

#[must_use]
fn hwb(hue: Component, white: Component, black: Component) -> Option<Rgb> {
    let fraction = |part| match part {
        Component::Percentage(value) | Component::Number(value) => Some(value / 100.0),
        Component::Degrees(_) => None,
    };
    let (white, black) = (fraction(white)?, fraction(black)?);
    let sum = white + black;
    if sum >= 1.0 {
        hue_colour(hue, 0.0, white / sum)
    } else {
        hue_colour(hue, 1.0 - sum, white)
    }
}

#[must_use]
fn hue_colour(hue: Component, chroma: f32, offset: f32) -> Option<Rgb> {
    let degrees = match hue {
        Component::Number(value) | Component::Degrees(value) => value,
        Component::Percentage(_) => return None,
    };
    let hue = degrees.rem_euclid(DEGREES_PER_TURN) / 60.0;
    let level = |shift: f32| {
        let sector = (hue + shift).rem_euclid(6.0);
        let ramp = (sector - 3.0).abs() - 1.0;
        (offset + chroma * ramp.clamp(0.0, 1.0)).clamp(0.0, 1.0) * CHANNEL_MAX
    };

    byte_colour(level(0.0), level(4.0), level(2.0))
}

fn byte_colour(red: f32, green: f32, blue: f32) -> Option<Rgb> {
    let unit = |value: f32| value.clamp(0.0, CHANNEL_MAX).round() / CHANNEL_MAX;
    Rgb::try_new(unit(red), unit(green), unit(blue)).ok()
}
