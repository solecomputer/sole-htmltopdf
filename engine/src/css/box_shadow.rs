use super::border::Naming;
use super::contracts::Property;
use super::declarations::{Outcome, parse_length_value};
use super::text_shadow::{Ink, ink_of};
use crate::contracts::{BoxShadowSpec, MOST_SHADOWS, ShadowInk, Spacing};

const NAMING: Naming = Naming {
    value: "box-shadow colour",
    keyword: "box-shadow",
};

const INSET: &str = "box-shadow: inset shadows are not drawn";

const TOO_MANY: &str = "box-shadow: only the first 8 shadows are drawn";

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "box-shadow" && name != "-webkit-box-shadow" {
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
        return match word.as_str() {
            "none" | "initial" | "unset"
                if super::colour_function::nothing_but_important_left(parser) =>
            {
                Outcome::Value(Property::BoxShadow(Vec::new()))
            }
            "none" | "initial" | "unset" => Outcome::Malformed,
            _ => Outcome::Refused(format!("box-shadow: {word}")),
        };
    }
    let mut kept: Vec<BoxShadowSpec> = Vec::new();
    let mut notices: Vec<&str> = Vec::new();
    let mut over = false;
    loop {
        match shadow(parser) {
            Ok(Read::Outer(spec)) => {
                if kept.len() < MOST_SHADOWS {
                    kept.push(spec);
                } else {
                    over = true;
                }
            }
            Ok(Read::Inset) => {
                if !notices.contains(&INSET) {
                    notices.push(INSET);
                }
            }
            Ok(Read::Refused(what)) => return Outcome::Refused(what),
            Err(()) => return Outcome::Malformed,
        }
        if parser.try_parse(cssparser::Parser::expect_comma).is_err() {
            break;
        }
    }
    if over {
        notices.push(TOO_MANY);
    }
    let property = Property::BoxShadow(kept);
    if notices.is_empty() {
        Outcome::Value(property)
    } else {
        Outcome::Translated {
            property,
            what: notices.join("; "),
        }
    }
}

enum Read {
    Outer(BoxShadowSpec),
    Inset,
    Refused(String),
}

fn shadow(parser: &mut cssparser::Parser<'_, '_>) -> Result<Read, ()> {
    let mut ink: Option<ShadowInk> = None;
    let mut lengths: Option<Vec<Spacing>> = None;
    let mut inset = false;
    loop {
        if parser
            .try_parse(|p| p.expect_ident_matching("inset"))
            .is_ok()
        {
            if inset {
                return Err(());
            }
            inset = true;
            continue;
        }
        let mut run: Vec<Spacing> = Vec::new();
        while run.len() < 4 {
            match parser.try_parse(parse_length_value) {
                Ok(length) => run.push(length),
                Err(_) => break,
            }
        }
        if !run.is_empty() {
            if lengths.is_some() {
                return Err(());
            }
            lengths = Some(run);
            continue;
        }
        if ink.is_some() {
            break;
        }
        match ink_of(parser, NAMING) {
            Ink::Read(read) => ink = Some(read),
            Ink::Refused(what) => return Ok(Read::Refused(what)),
            Ink::None => break,
        }
    }
    let run = lengths.ok_or(())?;
    let (dx, dy, blur, spread) = match run.as_slice() {
        [dx, dy] => (*dx, *dy, Spacing::points(0.0), Spacing::points(0.0)),
        [dx, dy, blur] => (*dx, *dy, *blur, Spacing::points(0.0)),
        [dx, dy, blur, spread] => (*dx, *dy, *blur, *spread),
        _ => return Err(()),
    };
    if blur.is_negative() {
        return Err(());
    }
    if inset {
        return Ok(Read::Inset);
    }
    Ok(Read::Outer(BoxShadowSpec {
        dx,
        dy,
        blur,
        spread,
        ink: ink.unwrap_or(ShadowInk::Current),
    }))
}
