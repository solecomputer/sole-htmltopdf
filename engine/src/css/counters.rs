use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::{CounterName, MAX_NAMES};

#[derive(Clone, Copy)]
enum Kind {
    Reset,
    Increment,
    Set,
}

impl Kind {
    fn of(name: &str) -> Option<Self> {
        match name {
            "counter-reset" => Some(Self::Reset),
            "counter-increment" => Some(Self::Increment),
            "counter-set" => Some(Self::Set),
            _ => None,
        }
    }

    fn default_value(self) -> i32 {
        match self {
            Self::Increment => 1,
            Self::Reset | Self::Set => 0,
        }
    }

    fn property(self, list: Vec<(CounterName, i32)>) -> Property {
        match self {
            Self::Reset => Property::CounterReset(list),
            Self::Increment => Property::CounterIncrement(list),
            Self::Set => Property::CounterSet(list),
        }
    }
}

#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "cssparser's token vocabulary is outside this crate; every token not listed is malformed here"
)]
pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    let kind = Kind::of(name)?;
    let mut list: Vec<(CounterName, i32)> = Vec::new();
    let mut first = true;
    loop {
        let state = parser.state();
        let Ok(token) = parser.next().cloned() else {
            break;
        };
        if token == cssparser::Token::Delim('!') {
            parser.reset(&state);
            break;
        }
        let cssparser::Token::Ident(word) = token else {
            return Some(Outcome::Malformed);
        };
        if first && word.eq_ignore_ascii_case("none") {
            return Some(if parser.is_exhausted() || nothing_but_important(parser) {
                Outcome::Value(kind.property(Vec::new()))
            } else {
                Outcome::Malformed
            });
        }
        first = false;
        if ["inherit", "initial", "unset", "revert", "revert-layer"]
            .iter()
            .any(|keyword| word.eq_ignore_ascii_case(keyword))
        {
            return Some(Outcome::Refused(format!("{name}: {word}")));
        }
        let Some(counter) = CounterName::try_new(&word) else {
            return Some(Outcome::Malformed);
        };
        if list.len() >= MAX_NAMES {
            return Some(Outcome::Refused(format!(
                "{name}: more than {MAX_NAMES} counters"
            )));
        }

        let state = parser.state();
        let value = match parser.next() {
            Ok(cssparser::Token::Number {
                int_value: Some(whole),
                ..
            }) => *whole,
            Ok(cssparser::Token::Number { .. }) => return Some(Outcome::Malformed),
            _ => {
                parser.reset(&state);
                kind.default_value()
            }
        };
        list.push((counter, value));
    }
    Some(if list.is_empty() {
        Outcome::Malformed
    } else {
        Outcome::Value(kind.property(list))
    })
}

fn nothing_but_important(parser: &mut cssparser::Parser<'_, '_>) -> bool {
    super::colour_function::nothing_but_important_left(parser)
}

pub(super) enum Call {
    Part(crate::css::ContentPart, Option<String>),

    Page,
    Malformed,
}

pub(super) fn call(function: &str, block: &mut cssparser::Parser<'_, '_>) -> Call {
    let Ok(word) = block.expect_ident_cloned() else {
        return Call::Malformed;
    };
    if function == "counter"
        && (word.eq_ignore_ascii_case("page") || word.eq_ignore_ascii_case("pages"))
    {
        while block.next().is_ok() {}
        return Call::Page;
    }
    let Some(name) = CounterName::try_new(&word) else {
        return Call::Malformed;
    };
    let separator = if function == "counters" {
        let comma = block.expect_comma().is_ok();
        let text = block.expect_string_cloned();
        match (comma, text) {
            (true, Ok(text)) => Some(std::sync::Arc::<str>::from(text.as_ref())),
            _ => return Call::Malformed,
        }
    } else {
        None
    };
    let mut unknown = None;
    let mut style = crate::contracts::ListStyleType::Decimal;
    if block.try_parse(cssparser::Parser::expect_comma).is_ok() {
        let Ok(style_word) = block.expect_ident_cloned() else {
            return Call::Malformed;
        };
        match super::lists::kind(&style_word.to_ascii_lowercase()) {
            Some(known) => style = known,
            None => unknown = Some(format!("counter style {style_word}")),
        }
    }
    if !block.is_exhausted() {
        return Call::Malformed;
    }
    let part = match separator {
        Some(separator) => crate::css::ContentPart::Counters {
            name,
            separator,
            style,
        },
        None => crate::css::ContentPart::Counter { name, style },
    };
    Call::Part(part, unknown)
}

pub(super) fn read_call(
    function: &str,
    parser: &mut cssparser::Parser<'_, '_>,
    parts: &mut Vec<crate::css::ContentPart>,
    omitted: &mut Vec<String>,
) -> bool {
    let called = parser
        .parse_nested_block(|block| Ok::<_, cssparser::ParseError<'_, ()>>(call(function, block)));
    match called {
        Ok(Call::Part(part, unknown)) => {
            parts.push(part);
            omitted.extend(unknown.map(|name| format!("{name} (drawn in decimal)")));
            true
        }
        Ok(Call::Page) => {
            omitted.push(format!("{function}(page)"));
            true
        }
        Ok(Call::Malformed) | Err(_) => false,
    }
}
