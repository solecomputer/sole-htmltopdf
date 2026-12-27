use super::calc::{function, parse_block};
use super::contracts::{Property, Quantity, SpecifiedLength};
use super::declarations::{Outcome, value_of};
use crate::contracts::{BoxWidthRules, FontSize};
use cssparser::{Parser, ParserInput, Token};

#[derive(Debug, PartialEq)]
enum Basis {
    Parent,
    Element,
}

#[derive(Debug, PartialEq)]
struct Term {
    prefix: String,
    length: SpecifiedLength,
    basis: Basis,
}

#[derive(Debug, PartialEq)]
pub(crate) struct MathDeclaration {
    name: String,
    terms: Vec<Term>,
    suffix: String,
    rules: BoxWidthRules,
}

impl MathDeclaration {
    #[must_use]
    pub(crate) fn read(name: &str, text: &str, rules: BoxWidthRules) -> Option<Outcome> {
        let mut input = ParserInput::new(text);
        let mut parser = Parser::new(&mut input);
        let mut cursor = parser.position();
        let mut terms = Vec::new();
        let mut size = matches!(name, "font" | "font-size");
        loop {
            let before = parser.position();
            let Ok(token) = parser.next_including_whitespace_and_comments() else {
                break;
            };
            if matches!(token, Token::Delim('/')) {
                size = false;
            }
            let Token::Function(word) = token else {
                continue;
            };
            let Some(kind) = function(word) else {
                parser
                    .parse_nested_block(|block| {
                        while block.next().is_ok() {}
                        Ok::<_, cssparser::ParseError<'_, ()>>(())
                    })
                    .ok()?;
                continue;
            };
            let Quantity::Length(length) = parse_block(&mut parser, kind).ok()? else {
                continue;
            };
            if !length.needs_font() {
                continue;
            }
            terms.push(Term {
                prefix: parser.slice(cursor..before).to_owned(),
                length,
                basis: if size { Basis::Parent } else { Basis::Element },
            });
            cursor = parser.position();
        }
        if terms.is_empty() {
            return None;
        }
        Some(
            Self {
                name: name.to_owned(),
                terms,
                suffix: parser.slice_from(cursor).to_owned(),
                rules,
            }
            .specified(text.len()),
        )
    }

    #[must_use]
    fn specified(self, bytes: usize) -> Outcome {
        match self.parse(None, None) {
            Outcome::Value(_) | Outcome::Translated { .. } => {
                if bytes > super::custom::MAX_TEXT_BYTES {
                    Outcome::Refused(format!("{}: font-dependent math over 16 KiB", self.name))
                } else {
                    Outcome::Value(Property::Math(std::sync::Arc::new(self)))
                }
            }
            other @ (Outcome::Refused(_) | Outcome::Malformed | Outcome::Unknown) => other,
        }
    }

    #[must_use]
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub(crate) fn font_size(&self, parent: FontSize) -> Option<crate::contracts::Spacing> {
        if !matches!(self.name.as_str(), "font" | "font-size") {
            return None;
        }
        match self.parse(Some(parent), None) {
            Outcome::Value(Property::FontSize(size)) => Some(size),
            Outcome::Value(Property::Font(parts))
            | Outcome::Translated {
                property: Property::Font(parts),
                ..
            } => Some(parts.size),
            Outcome::Value(_)
            | Outcome::Refused(_)
            | Outcome::Unknown
            | Outcome::Malformed
            | Outcome::Translated { .. } => None,
        }
    }

    #[must_use]
    pub(crate) fn settle(&self, parent: FontSize, element: FontSize) -> Outcome {
        self.parse(Some(parent), Some(element))
    }

    fn parse(&self, parent: Option<FontSize>, element: Option<FontSize>) -> Outcome {
        let mut text = String::new();
        for term in &self.terms {
            text.push_str(&term.prefix);
            let font = match term.basis {
                Basis::Parent => parent,
                Basis::Element => element,
            };
            let points = if let Some(font) = font {
                let Some(points) = term.length.resolve(font) else {
                    return Outcome::Malformed;
                };
                points
            } else if term.length.negative_for_any_font() {
                -1.0
            } else {
                1.0
            };

            text.push_str("calc(");
            text.push_str(&points.to_string());
            text.push_str("pt)");
        }
        text.push_str(&self.suffix);
        let mut input = ParserInput::new(&text);
        let mut parser = Parser::new(&mut input);
        let result = value_of(&self.name, &mut parser, None, self.rules);
        if matches!(result, Outcome::Refused(_)) || parser.is_exhausted() {
            result
        } else {
            Outcome::Malformed
        }
    }
}
