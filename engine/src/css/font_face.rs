use cssparser::{DeclarationParser, ParserInput, RuleBodyItemParser, RuleBodyParser};

use crate::contracts::{FontStyle, FontWeight};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FaceRule {
    pub(crate) family: String,
    pub(crate) sources: Vec<FaceSource>,
    pub(crate) weight: FontWeight,
    pub(crate) style: FontStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FaceSource {
    Url {
        value: String,
        format: Option<String>,
    },
    Local(String),
}

pub(crate) enum ParsedFace {
    Rule(FaceRule, Vec<String>),

    Range(FaceRule, FaceRule, Vec<String>),
    Malformed,
    Unsupported(String),
}

pub(crate) fn parse(block: &str) -> ParsedFace {
    let mut collector = Collector::default();
    let mut input = ParserInput::new(block);
    let mut parser = cssparser::Parser::new(&mut input);
    let malformed = RuleBodyParser::new(&mut parser, &mut collector)
        .filter(Result::is_err)
        .count();
    if malformed > 0 {
        return ParsedFace::Malformed;
    }
    let (Some(family), Some(sources)) = (collector.family, collector.sources) else {
        return ParsedFace::Malformed;
    };
    if sources.is_empty() {
        return ParsedFace::Unsupported(
            collector
                .unsupported
                .into_iter()
                .next()
                .unwrap_or_else(|| "@font-face src".to_owned()),
        );
    }
    let style = collector.style.unwrap_or(FontStyle::Normal);
    let face = |weight| FaceRule {
        family: family.clone(),
        sources: sources.clone(),
        weight,
        style,
    };
    match collector.weight.unwrap_or(Weights::One(FontWeight::Normal)) {
        Weights::One(weight) => ParsedFace::Rule(face(weight), collector.unsupported),
        Weights::Both => ParsedFace::Range(
            face(FontWeight::Normal),
            face(FontWeight::Bold),
            collector.unsupported,
        ),
    }
}

#[derive(Clone, Copy)]
enum Weights {
    One(FontWeight),
    Both,
}

fn weight_value(parser: &mut cssparser::Parser<'_, '_>) -> Option<f32> {
    let token = parser.next().ok()?;
    if let cssparser::Token::Number { value, .. } = token {
        return (1.0..=1000.0).contains(value).then_some(*value);
    }
    let cssparser::Token::Ident(word) = token else {
        return None;
    };
    if word.eq_ignore_ascii_case("normal") {
        Some(400.0)
    } else {
        word.eq_ignore_ascii_case("bold").then_some(700.0)
    }
}

fn weights(parser: &mut cssparser::Parser<'_, '_>) -> Option<Weights> {
    let low = weight_value(parser)?;
    let high = if parser.is_exhausted() {
        low
    } else {
        weight_value(parser)?
    };
    if !parser.is_exhausted() {
        return None;
    }
    let holds = |weight| (low..=high).contains(&weight);
    match (holds(400.0), holds(700.0)) {
        (true, true) => Some(Weights::Both),
        (true, false) => Some(Weights::One(FontWeight::Normal)),
        (false, true) => Some(Weights::One(FontWeight::Bold)),
        (false, false) => None,
    }
}

#[derive(Default)]
struct Collector {
    family: Option<String>,
    sources: Option<Vec<FaceSource>>,
    weight: Option<Weights>,
    style: Option<FontStyle>,
    unsupported: Vec<String>,
}

impl<'i> DeclarationParser<'i> for Collector {
    type Declaration = ();
    type Error = ();

    fn parse_value<'t>(
        &mut self,
        name: cssparser::CowRcStr<'i>,
        parser: &mut cssparser::Parser<'i, 't>,
        _start: &cssparser::ParserState,
    ) -> Result<(), cssparser::ParseError<'i, ()>> {
        let lowered = name.to_ascii_lowercase();
        match lowered.as_str() {
            "font-family" => {
                let family = parser
                    .try_parse(|input| input.expect_string().map(ToString::to_string))
                    .or_else(|_| parser.expect_ident().map(ToString::to_string))
                    .map_err(basic)?;
                require_end(parser)?;
                self.family = Some(family);
            }
            "src" => {
                let (sources, had_unsupported) = parse_sources(parser);
                if had_unsupported {
                    self.unsupported.push("@font-face src arm".to_owned());
                }
                self.sources = Some(sources);
            }
            "font-weight" => {
                self.weight = weights(parser);
                if self.weight.is_none() {
                    self.unsupported
                        .push("@font-face font-weight value".to_owned());
                    while parser.next().is_ok() {}
                }
            }
            "font-style" => {
                let style = parser
                    .expect_ident()
                    .map(|value| value.to_ascii_lowercase())
                    .map_err(basic)?;
                if !parser.is_exhausted() {
                    self.unsupported
                        .push("@font-face font-style value".to_owned());
                    while parser.next().is_ok() {}
                }
                self.style = match style.as_str() {
                    "normal" => Some(FontStyle::Normal),
                    "italic" => Some(FontStyle::Italic),
                    _ => {
                        self.unsupported
                            .push(format!("@font-face font-style: {style}"));
                        None
                    }
                };
            }
            other => {
                self.unsupported
                    .push(format!("@font-face descriptor: {other}"));
                while parser.next().is_ok() {}
            }
        }
        Ok(())
    }
}

fn parse_sources(parser: &mut cssparser::Parser<'_, '_>) -> (Vec<FaceSource>, bool) {
    let mut arms = 0_usize;
    let sources = parser.parse_comma_separated_ignoring_errors(|parser| {
        arms = arms.saturating_add(1);
        let source = if let Ok(local) = parser.try_parse(|input| {
            input.expect_function_matching("local")?;
            input.parse_nested_block(|nested| {
                let value = nested
                    .try_parse(|inner| inner.expect_string().map(ToString::to_string))
                    .or_else(|_| nested.expect_ident().map(ToString::to_string))
                    .map_err(basic)?;
                require_end(nested)?;
                Ok(value)
            })
        }) {
            FaceSource::Local(local)
        } else {
            let value = parser
                .expect_url()
                .map(|value| value.to_string())
                .map_err(basic)?;
            let format = parser
                .try_parse(|input| {
                    input.expect_function_matching("format")?;
                    input.parse_nested_block(|nested| {
                        let value: String = nested
                            .try_parse(|inner| inner.expect_string().map(ToString::to_string))
                            .or_else(|_| nested.expect_ident().map(ToString::to_string))
                            .map_err(basic)?;
                        require_end(nested)?;
                        Ok(value.to_ascii_lowercase())
                    })
                })
                .ok();
            FaceSource::Url { value, format }
        };
        require_end(parser)?;
        Ok(source)
    });
    let had_unsupported = sources.len() != arms;
    (sources, had_unsupported)
}

fn require_end<'i>(
    parser: &mut cssparser::Parser<'i, '_>,
) -> Result<(), cssparser::ParseError<'i, ()>> {
    if parser.is_exhausted() {
        Ok(())
    } else {
        Err(parser.new_custom_error::<(), ()>(()))
    }
}

fn basic(error: cssparser::BasicParseError<'_>) -> cssparser::ParseError<'_, ()> {
    error.into()
}

impl cssparser::AtRuleParser<'_> for Collector {
    type Prelude = ();
    type AtRule = ();
    type Error = ();
}

impl cssparser::QualifiedRuleParser<'_> for Collector {
    type Prelude = ();
    type QualifiedRule = ();
    type Error = ();
}

impl RuleBodyItemParser<'_, (), ()> for Collector {
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        false
    }
}
