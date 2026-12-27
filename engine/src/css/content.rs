use std::sync::Arc;

use super::contracts::{ContentPart, ContentValue, Property};
use super::declarations::Outcome;
use crate::contracts::QuoteKind;

const MAX_PARTS: usize = 64;

#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "cssparser's token vocabulary is outside this crate; every token not listed is malformed here"
)]
pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "content" {
        return None;
    }
    let mut parts: Vec<ContentPart> = Vec::new();
    let mut omitted: Vec<String> = Vec::new();
    let mut keyword: Option<ContentValue> = None;
    let mut count = 0_usize;
    loop {
        let state = parser.state();
        let Ok(token) = parser.next().cloned() else {
            break;
        };
        if token == cssparser::Token::Delim('!') {
            parser.reset(&state);
            break;
        }
        count += 1;
        if count > MAX_PARTS {
            return Some(Outcome::Refused("content: more than 64 parts".to_owned()));
        }
        match token {
            cssparser::Token::QuotedString(text) => {
                parts.push(ContentPart::Text(Arc::from(text.as_ref())));
            }
            cssparser::Token::Ident(word) => {
                let word = word.to_ascii_lowercase();
                match word.as_str() {
                    "none" | "normal" | "unset" | "initial" | "revert" | "revert-layer"
                    | "inherit" => keyword = Some(ContentValue::Suppressed),
                    "open-quote" => parts.push(ContentPart::Quote(QuoteKind::Open)),
                    "close-quote" => parts.push(ContentPart::Quote(QuoteKind::Close)),
                    "no-open-quote" => parts.push(ContentPart::Quote(QuoteKind::NoOpen)),
                    "no-close-quote" => parts.push(ContentPart::Quote(QuoteKind::NoClose)),
                    _ => return Some(Outcome::Malformed),
                }
            }
            cssparser::Token::Function(function) => {
                let function = function.to_ascii_lowercase();
                if matches!(function.as_str(), "counter" | "counters") {
                    if !super::counters::read_call(&function, parser, &mut parts, &mut omitted) {
                        return Some(Outcome::Malformed);
                    }
                    continue;
                }
                let inner = parser.parse_nested_block(|block| {
                    let attribute = block
                        .try_parse(cssparser::Parser::expect_ident_cloned)
                        .map(|ident| ident.to_ascii_lowercase());

                    let more = !block.is_exhausted();
                    while block.next().is_ok() {}
                    Ok::<_, cssparser::ParseError<'_, ()>>(attribute.ok().map(|name| (name, more)))
                });
                match (function.as_str(), inner) {
                    ("attr", Ok(Some((attribute, more)))) => {
                        parts.push(ContentPart::Attribute(Arc::from(attribute.as_str())));
                        if more {
                            omitted.push("the type or fallback of attr()".to_owned());
                        }
                    }
                    ("attr", _) => return Some(Outcome::Malformed),
                    _ => omitted.push(format!("{function}()")),
                }
            }
            cssparser::Token::UnquotedUrl(_) => omitted.push("url()".to_owned()),

            cssparser::Token::Delim('/') => {
                while parser.next().is_ok() {}
                break;
            }
            _ => return Some(Outcome::Malformed),
        }
    }
    if count == 0 {
        return Some(Outcome::Malformed);
    }
    let value = match keyword {
        Some(_) if count > 1 => return Some(Outcome::Malformed),
        Some(value) => value,
        None => ContentValue::Parts(parts.into()),
    };
    Some(if omitted.is_empty() {
        Outcome::Value(Property::Content(value))
    } else {
        Outcome::Translated {
            property: Property::Content(value),
            what: format!(
                "content: {} is not generated and was left out",
                omitted.join(", ")
            ),
        }
    })
}
