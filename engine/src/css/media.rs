use super::contracts::{MediaValue, Sampled};
use crate::contracts::{Evaluated, MediaEnvironment, MediaResolution};
use cssparser::{Delimiter, ParseError, Parser, ParserInput, Token};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Admits {
    Yes,

    BySheet,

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
        QueryResult::BySheet => Admits::BySheet,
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
    BySheet,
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
    let mut by_sheet = false;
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
        match modern_member(member, environment, Some(environment.paper)) {
            MediaValue::Known(true) => {
                if matches!(
                    modern_member(member, environment, None),
                    MediaValue::Known(true)
                ) {
                    return QueryResult::Yes;
                }
                by_sheet = true;
            }
            MediaValue::Known(false) => {}
            MediaValue::Unsupported => unsupported.record(name),
            MediaValue::Malformed => malformed.record(name),
        }
        if parser.expect_comma().is_err() {
            break;
        }
    }
    if by_sheet {
        return QueryResult::BySheet;
    }
    QueryResult::No {
        unsupported,
        malformed,
    }
}

#[must_use]
fn modern_member(
    source: &str,
    environment: MediaEnvironment,
    paper: Option<crate::contracts::PageSize>,
) -> MediaValue {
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
        Prefix::Bare => return feature_chain(source, environment, paper, true, false),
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
    feature_chain(rest, environment, paper, base, negated)
}

#[must_use]
fn feature_chain(
    source: &str,
    environment: MediaEnvironment,
    paper: Option<crate::contracts::PageSize>,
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
        let feature =
            parser
                .parse_nested_block(|part| {
                    let start = part.position();
                    while part.next().is_ok() {}
                    let text = part.slice_from(start);
                    Ok::<_, ParseError<'_, ()>>(document_feature(text, paper).unwrap_or_else(
                        || super::resolution::evaluate(text, environment.resolution),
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
fn discrete_pair(
    parser: &mut Parser<'_, '_>,
    first: &str,
    second: &str,
    matches_first: bool,
) -> MediaValue {
    if parser.is_exhausted() {
        return MediaValue::Known(true);
    }
    if parser.expect_colon().is_err() {
        return MediaValue::Malformed;
    }
    let value = match parser.expect_ident_cloned() {
        Ok(word) if word.eq_ignore_ascii_case(first) => matches_first,
        Ok(word) if word.eq_ignore_ascii_case(second) => !matches_first,
        _ => return MediaValue::Malformed,
    };
    if parser.is_exhausted() {
        MediaValue::Known(value)
    } else {
        MediaValue::Malformed
    }
}

#[must_use]
fn document_feature(source: &str, paper: Option<crate::contracts::PageSize>) -> Option<MediaValue> {
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    let Ok(name) = parser.try_parse(Parser::expect_ident_cloned) else {
        return value_first_range(&mut parser, paper?);
    };
    let name = name.to_ascii_lowercase();

    if name == "prefers-color-scheme" {
        return Some(discrete_pair(&mut parser, "light", "dark", true));
    }
    let paper = paper?;
    if name == "orientation" {
        let portrait = paper.height().get() >= paper.width().get();
        return Some(discrete_pair(
            &mut parser,
            "portrait",
            "landscape",
            portrait,
        ));
    }
    let extent = match name.as_str() {
        "width" | "min-width" | "max-width" => paper.width().get(),
        "height" | "min-height" | "max-height" => paper.height().get(),
        _ => return None,
    };
    if parser.is_exhausted() {
        return Some(if matches!(name.as_str(), "width" | "height") {
            MediaValue::Known(true)
        } else {
            MediaValue::Malformed
        });
    }
    let operation = if parser.try_parse(Parser::expect_colon).is_ok() {
        match name.as_str() {
            "min-width" | "min-height" => Comparison::AtLeast,
            "max-width" | "max-height" => Comparison::AtMost,
            _ => Comparison::Equal,
        }
    } else if matches!(name.as_str(), "width" | "height") {
        let Some(operation) = Comparison::read(&mut parser) else {
            return Some(MediaValue::Malformed);
        };
        operation
    } else {
        return Some(MediaValue::Malformed);
    };
    Some(final_bound(&mut parser, extent, operation))
}

#[derive(Clone, Copy)]
enum Comparison {
    Less,
    AtMost,
    Equal,
    AtLeast,
    Greater,
}

impl Comparison {
    #[must_use]
    fn read(parser: &mut Parser<'_, '_>) -> Option<Self> {
        let Token::Delim(symbol) = parser.next().ok()? else {
            return None;
        };
        let less = match symbol {
            '=' => return Some(Self::Equal),
            '<' => true,
            '>' => false,
            _ => return None,
        };
        let inclusive = parser
            .try_parse(|p| match p.next_including_whitespace() {
                Ok(Token::Delim('=')) => Ok(()),
                _ => Err(()),
            })
            .is_ok();
        Some(match (less, inclusive) {
            (true, false) => Self::Less,
            (true, true) => Self::AtMost,
            (false, true) => Self::AtLeast,
            (false, false) => Self::Greater,
        })
    }

    #[must_use]
    fn reversed(self) -> Self {
        match self {
            Self::Less => Self::Greater,
            Self::AtMost => Self::AtLeast,
            Self::Equal => Self::Equal,
            Self::AtLeast => Self::AtMost,
            Self::Greater => Self::Less,
        }
    }

    #[must_use]
    fn chains_with(self, next: Self) -> bool {
        match self {
            Self::Less | Self::AtMost => matches!(next, Self::Less | Self::AtMost),
            Self::Greater | Self::AtLeast => matches!(next, Self::Greater | Self::AtLeast),
            Self::Equal => false,
        }
    }

    #[must_use]
    fn holds(self, extent: f32, threshold: f32) -> bool {
        let same = threshold > 0.0 && crate::contracts::matches_total(extent, threshold);
        match self {
            Self::Less => !same && extent < threshold,
            Self::AtMost => same || extent < threshold,
            Self::Equal => same,
            Self::AtLeast => same || extent > threshold,
            Self::Greater => !same && extent > threshold,
        }
    }
}

enum SheetLength {
    Points(f32),
    Unsupported,
    Malformed,
}

impl SheetLength {
    #[must_use]
    fn read(parser: &mut Parser<'_, '_>) -> Self {
        match parser.next() {
            Ok(Token::Dimension { value, unit, .. }) => super::calc::length_of(*value, unit)
                .and_then(|length| length.resolve(crate::contracts::FontSize::DEFAULT).ok())
                .map_or(Self::Unsupported, |length| Self::Points(length.get())),
            Ok(Token::Number { value: 0.0, .. }) => Self::Points(0.0),
            Ok(Token::Function(_)) => Self::Unsupported,
            Ok(_) | Err(_) => Self::Malformed,
        }
    }

    #[must_use]
    fn compare(self, extent: f32, operation: Comparison) -> MediaValue {
        match self {
            Self::Points(length) => MediaValue::Known(operation.holds(extent, length)),
            Self::Unsupported => MediaValue::Unsupported,
            Self::Malformed => MediaValue::Malformed,
        }
    }
}

#[must_use]
fn final_bound(parser: &mut Parser<'_, '_>, extent: f32, operation: Comparison) -> MediaValue {
    let threshold = SheetLength::read(parser);
    if parser.is_exhausted() {
        threshold.compare(extent, operation)
    } else {
        MediaValue::Malformed
    }
}

#[must_use]
fn value_first_range(
    parser: &mut Parser<'_, '_>,
    paper: crate::contracts::PageSize,
) -> Option<MediaValue> {
    use MediaValue::{Known, Malformed, Unsupported};
    let start = parser.state();
    let numeric = matches!(
        parser.next(),
        Ok(Token::Number { .. } | Token::Dimension { .. })
    );
    parser.reset(&start);
    let left = SheetLength::read(parser);

    if parser.try_parse(|p| p.expect_delim('/')).is_ok() {
        return None;
    }
    let Some(operation) = Comparison::read(parser) else {
        return numeric.then_some(Malformed);
    };
    let Ok(name) = parser.expect_ident() else {
        return numeric.then_some(Malformed);
    };
    let name = name.to_ascii_lowercase();
    let extent = match name.as_str() {
        "width" => paper.width().get(),
        "height" => paper.height().get(),
        "min-width" | "min-height" | "max-width" | "max-height" => {
            return Some(MediaValue::Malformed);
        }
        _ => return None,
    };
    let first = left.compare(extent, operation.reversed());
    if parser.is_exhausted() {
        return Some(first);
    }
    let Some(next) = Comparison::read(parser).filter(|next| operation.chains_with(*next)) else {
        return Some(MediaValue::Malformed);
    };

    let last = final_bound(parser, extent, next);
    Some(match (first, last) {
        (Malformed, Malformed | Known(_) | Unsupported) | (Known(_) | Unsupported, Malformed) => {
            Malformed
        }
        (Unsupported, Known(_) | Unsupported) | (Known(_), Unsupported) => Unsupported,
        (Known(a), Known(b)) => Known(a && b),
    })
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
