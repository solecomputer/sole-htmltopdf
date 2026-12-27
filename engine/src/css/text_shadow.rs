use super::border::{self, Colour, Naming, SpecifiedColour};
use super::contracts::Property;
use super::declarations::{Outcome, parse_length_value};
use crate::contracts::{ShadowInk, TextShadowSpec};

const NAMING: Naming = Naming {
    value: "text-shadow colour",
    keyword: "text-shadow",
};

const BLUR: &str = "text-shadow: the blur radius is not drawn; the shadow is sharp";

const SEVERAL: &str = "text-shadow: only the first of several shadows is drawn";

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "text-shadow" {
        return None;
    }
    Some(read(parser))
}

fn read(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let keyword = parser.try_parse(|p| {
        let word = p.expect_ident()?.to_ascii_lowercase();
        if matches!(
            word.as_str(),
            "none" | "inherit" | "initial" | "unset" | "revert" | "revert-layer"
        ) {
            Ok(word)
        } else {
            Err(p.new_custom_error::<(), ()>(()))
        }
    });
    if let Ok(word) = keyword {
        return if word == "none" && super::colour_function::nothing_but_important_left(parser) {
            Outcome::Value(Property::TextShadow(None))
        } else if word == "none" {
            Outcome::Malformed
        } else {
            Outcome::Refused(format!("text-shadow: {word}"))
        };
    }
    let mut notices: Vec<&str> = Vec::new();
    let first = match shadow(parser) {
        Ok(Read::Shadow { spec, blurred }) => {
            if blurred {
                notices.push(BLUR);
            }
            spec
        }
        Ok(Read::Refused(what)) => return Outcome::Refused(what),
        Err(()) => return Outcome::Malformed,
    };
    while parser.try_parse(cssparser::Parser::expect_comma).is_ok() {
        match shadow(parser) {
            Ok(Read::Shadow { blurred, .. }) => {
                if blurred && !notices.contains(&BLUR) {
                    notices.push(BLUR);
                }
            }
            Ok(Read::Refused(what)) => return Outcome::Refused(what),
            Err(()) => return Outcome::Malformed,
        }
        if !notices.contains(&SEVERAL) {
            notices.push(SEVERAL);
        }
    }
    let property = Property::TextShadow(Some(first));
    if notices.is_empty() {
        Outcome::Value(property)
    } else {
        Outcome::Translated {
            property,
            what: notices.join("; "),
        }
    }
}

pub(super) enum Ink {
    Read(ShadowInk),
    Refused(String),

    None,
}

pub(super) fn ink_of(parser: &mut cssparser::Parser<'_, '_>, naming: Naming) -> Ink {
    if let Ok((colour, alpha)) = super::colour_function::translucent_member(parser) {
        return Ink::Read(ShadowInk::Translucent { colour, alpha });
    }

    if parser
        .try_parse(|p| p.expect_ident_matching("transparent"))
        .is_ok()
    {
        return Ink::Read(ShadowInk::Translucent {
            colour: crate::contracts::Rgb::BLACK,
            alpha: 0.0,
        });
    }

    let before = parser.state();
    match border::colour(parser, naming) {
        Colour::Used(SpecifiedColour::Explicit(rgb)) => Ink::Read(ShadowInk::Opaque(rgb)),
        Colour::Used(SpecifiedColour::CurrentColor) => Ink::Read(ShadowInk::Current),
        Colour::Refused(what) => Ink::Refused(what),
        Colour::Malformed => {
            parser.reset(&before);
            Ink::None
        }
    }
}

enum Read {
    Shadow { spec: TextShadowSpec, blurred: bool },
    Refused(String),
}

fn shadow(parser: &mut cssparser::Parser<'_, '_>) -> Result<Read, ()> {
    let mut ink: Option<ShadowInk> = None;
    let mut lengths: Vec<crate::contracts::Spacing> = Vec::new();

    let mut split = false;
    loop {
        if let Ok(length) = parser.try_parse(parse_length_value) {
            if lengths.len() >= 3 || split {
                return Err(());
            }
            lengths.push(length);
            continue;
        }
        if ink.is_some() {
            break;
        }
        split = !lengths.is_empty();
        match ink_of(parser, NAMING) {
            Ink::Read(read) => ink = Some(read),
            Ink::Refused(what) => return Ok(Read::Refused(what)),
            Ink::None => break,
        }
    }
    let (dx, dy, blur) = match lengths.as_slice() {
        [dx, dy] => (*dx, *dy, None),
        [dx, dy, blur] => (*dx, *dy, Some(*blur)),
        _ => return Err(()),
    };
    if blur.is_some_and(crate::contracts::Spacing::is_negative) {
        return Err(());
    }
    let blurred = blur.is_some_and(|blur| !blur.is_zero());
    Ok(Read::Shadow {
        spec: TextShadowSpec {
            dx,
            dy,
            ink: ink.unwrap_or(ShadowInk::Current),
        },
        blurred,
    })
}
