use super::contracts::{MediaValue, Sampled};
use crate::contracts::{Evaluated, MediaEnvironment, MediaResolution};
use cssparser::{Delimiter, ParseError, Parser, ParserInput, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Admits {
    Yes,

    No,
}

pub(crate) fn admits_quietly(list: &str, medium: MediaEnvironment) -> Admits {
    admits(
        list,
        medium,
        &mut Sampled::default(),
        &mut Sampled::default(),
    )
}

pub(crate) fn admits(
    list: &str,
    environment: MediaEnvironment,
    unsupported: &mut Sampled,
    malformed: &mut Sampled,
) -> Admits {
    if matches!(environment.resolution, MediaResolution::Unsupported) {
        return admits_types(list, environment.medium, unsupported, malformed);
    }
    match modern_list(list, environment) {
        QueryResult::Yes => Admits::Yes,
        QueryResult::No {
            unsupported: missed,
            malformed: invalid,
        } => {
            unsupported.merge(&missed);
            malformed.merge(&invalid);
            Admits::No
        }
    }
}

fn admits_types(
    list: &str,
    medium: Evaluated,
    unsupported: &mut Sampled,
    malformed: &mut Sampled,
) -> Admits {
    let without = super::scan::without_comments(list);
    let list = without.trim();

    if list.is_empty() {
        return Admits::Yes;
    }

    let mut aside_unsupported = Sampled::default();
    let mut aside_malformed = Sampled::default();
    let mut any = false;
    for member in split_top_level(list) {
        if evaluate(
            member.trim(),
            medium,
            &mut aside_unsupported,
            &mut aside_malformed,
        ) {
            any = true;
        }
    }
    if any {
        return Admits::Yes;
    }
    unsupported.merge(&aside_unsupported);
    malformed.merge(&aside_malformed);
    Admits::No
}

enum QueryResult {
    Yes,
    No {
        unsupported: Sampled,
        malformed: Sampled,
    },
}

#[derive(Debug, Clone, Copy)]
enum Prefix {
    Bare,
    Type(bool),
    Not,
    Only,
}

#[must_use]
fn modern_list(source: &str, environment: MediaEnvironment) -> QueryResult {
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    if parser.is_exhausted() {
        return QueryResult::Yes;
    }
    let mut unsupported = Sampled::default();
    let mut malformed = Sampled::default();
    loop {
        let member = parser.parse_until_before(Delimiter::Comma, |part| {
            let start = part.position();
            while part.next().is_ok() {}
            Ok::<_, ParseError<'_, ()>>(part.slice_from(start))
        });
        let Ok(member) = member else {
            malformed.record(source);
            break;
        };
        let member = member.trim();
        let name = if member.is_empty() {
            "<empty media query>"
        } else {
            member
        };
        match modern_member(member, environment) {
            MediaValue::Known(true) => return QueryResult::Yes,
            MediaValue::Known(false) => {}
            MediaValue::Unsupported => unsupported.record(name),
            MediaValue::Malformed => malformed.record(name),
        }
        if parser.expect_comma().is_err() {
            break;
        }
    }
    QueryResult::No {
        unsupported,
        malformed,
    }
}

#[must_use]
fn modern_member(source: &str, environment: MediaEnvironment) -> MediaValue {
    if !super::scan::balanced_parentheses(source) {
        return MediaValue::Malformed;
    }
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    let prefix = match parser.next() {
        Ok(Token::ParenthesisBlock) => Prefix::Bare,
        Ok(Token::Ident(name)) if name.eq_ignore_ascii_case("not") => Prefix::Not,
        Ok(Token::Ident(name)) if name.eq_ignore_ascii_case("only") => Prefix::Only,
        Ok(Token::Ident(name)) if valid_type_name(name) => {
            Prefix::Type(matches_type(name, environment.medium))
        }
        Ok(Token::Function(_)) => return MediaValue::Unsupported,
        Ok(_) | Err(_) => return MediaValue::Malformed,
    };
    let (base, negated) = match prefix {
        Prefix::Bare => return feature_chain(source, environment, true, false),
        Prefix::Type(value) => (value, false),
        Prefix::Not | Prefix::Only => {
            let negated = matches!(prefix, Prefix::Not);
            let value = match parser.next() {
                Ok(Token::Ident(name)) if valid_type_name(name) => {
                    matches_type(name, environment.medium)
                }
                Ok(Token::ParenthesisBlock) if negated => return MediaValue::Unsupported,
                Ok(_) | Err(_) => return MediaValue::Malformed,
            };
            (value, negated)
        }
    };
    if parser.is_exhausted() {
        return MediaValue::Known(if negated { !base } else { base });
    }
    if parser.expect_ident_matching("and").is_err() {
        return MediaValue::Malformed;
    }
    let Some(rest) = source.get(parser.position().byte_index()..) else {
        return MediaValue::Malformed;
    };
    feature_chain(rest, environment, base, negated)
}

#[must_use]
fn feature_chain(
    source: &str,
    environment: MediaEnvironment,
    base: bool,
    negated: bool,
) -> MediaValue {
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    let mut value = MediaValue::Known(base);
    loop {
        if !matches!(parser.next(), Ok(Token::ParenthesisBlock)) {
            return MediaValue::Malformed;
        }
        let feature = parser
            .parse_nested_block(|part| {
                let start = part.position();
                while part.next().is_ok() {}
                Ok::<_, ParseError<'_, ()>>(super::resolution::evaluate(
                    part.slice_from(start),
                    environment.resolution,
                ))
            })
            .unwrap_or(MediaValue::Malformed);
        value = conjunction(value, feature);
        if matches!(value, MediaValue::Malformed) {
            return value;
        }
        if parser.is_exhausted() {
            break;
        }
        match parser.next() {
            Ok(Token::Ident(name)) if name.eq_ignore_ascii_case("and") => {}
            Ok(Token::Ident(name)) if name.eq_ignore_ascii_case("or") => {
                return MediaValue::Unsupported;
            }
            Ok(_) | Err(_) => return MediaValue::Malformed,
        }
    }
    match value {
        MediaValue::Known(value) => MediaValue::Known(if negated { !value } else { value }),
        MediaValue::Unsupported => MediaValue::Unsupported,
        MediaValue::Malformed => MediaValue::Malformed,
    }
}

#[must_use]
fn conjunction(left: MediaValue, right: MediaValue) -> MediaValue {
    match left {
        MediaValue::Malformed => MediaValue::Malformed,
        MediaValue::Known(true) => right,
        MediaValue::Known(false) => match right {
            MediaValue::Malformed => MediaValue::Malformed,
            MediaValue::Known(false | true) | MediaValue::Unsupported => MediaValue::Known(false),
        },
        MediaValue::Unsupported => match right {
            MediaValue::Malformed => MediaValue::Malformed,
            MediaValue::Known(false) => MediaValue::Known(false),
            MediaValue::Known(true) | MediaValue::Unsupported => MediaValue::Unsupported,
        },
    }
}

#[must_use]
fn valid_type_name(name: &str) -> bool {
    !["not", "only", "and", "or", "layer"]
        .iter()
        .any(|reserved| name.eq_ignore_ascii_case(reserved))
}

fn evaluate(
    member: &str,
    medium: Evaluated,
    unsupported: &mut Sampled,
    malformed: &mut Sampled,
) -> bool {
    if member.is_empty() {
        malformed.record("<empty media query>");
        return false;
    }

    if member.matches('(').count() != member.matches(')').count() {
        malformed.record(member);
        return false;
    }
    let has_feature = member.contains('(');
    if has_feature && let Some(decided) = decided_by_type_alone(member, medium) {
        return decided;
    }
    if has_feature {
        unsupported.record(member);
        return false;
    }
    let mut words = member.split_whitespace();
    let Some(first) = words.next() else {
        malformed.record("<empty media query>");
        return false;
    };

    let qualifier = first.eq_ignore_ascii_case("not") || first.eq_ignore_ascii_case("only");
    let (negated, name) = if qualifier {
        let Some(name) = words.next() else {
            malformed.record(member);
            return false;
        };
        (first.eq_ignore_ascii_case("not"), name)
    } else {
        (false, first)
    };

    if words.next().is_some() {
        malformed.record(member);
        return false;
    }
    if !is_identifier(name) {
        malformed.record(member);
        return false;
    }
    let matches = matches_type(name, medium);
    if negated { !matches } else { matches }
}

fn decided_by_type_alone(member: &str, medium: Evaluated) -> Option<bool> {
    let mut words = member.split_whitespace();
    let first = words.next()?;

    if first.starts_with('(') {
        return None;
    }

    let negated = first.eq_ignore_ascii_case("not");
    let name = if negated || first.eq_ignore_ascii_case("only") {
        words.next()?
    } else {
        first
    };
    if name.starts_with('(') || name.eq_ignore_ascii_case("all") {
        return None;
    }

    (!matches_type(name, medium)).then_some(negated)
}

fn is_identifier(name: &str) -> bool {
    let ident_char = |c: char| c.is_alphanumeric() || c == '-' || c == '_' || !c.is_ascii();
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| !first.is_ascii_digit() && ident_char(first))
        && characters.all(ident_char)
}

fn matches_type(name: &str, medium: Evaluated) -> bool {
    if name.eq_ignore_ascii_case("all") {
        return true;
    }
    match medium {
        Evaluated::Print => name.eq_ignore_ascii_case("print"),
        Evaluated::Screen => name.eq_ignore_ascii_case("screen"),
    }
}

fn split_top_level(list: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0_usize;
    let mut start = 0_usize;
    for (index, character) in list.char_indices() {
        match character {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(list.get(start..index).unwrap_or_default());
                start = index.saturating_add(1);
            }
            _ => {}
        }
    }
    out.push(list.get(start..).unwrap_or_default());
    out
}
