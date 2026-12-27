use super::contracts::MathTokens;
use cssparser::{Parser, ParserInput, Token};

pub(crate) const MAX_TEXT_BYTES: usize = 16 * 1024;

pub(crate) const MAX_NESTING: usize = 32;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Scan {
    pub(crate) has_var: bool,
    pub(crate) math: MathTokens,

    pub(crate) unusable: bool,
}

#[derive(Debug)]
pub(crate) struct Raw<'i> {
    pub(crate) text: &'i str,
    pub(crate) important: bool,
    pub(crate) scan: Scan,
}

pub(crate) fn read_raw<'i>(parser: &mut Parser<'i, '_>) -> Raw<'i> {
    let start = parser.position();
    let mut end = None;
    loop {
        match parser.next_including_whitespace() {
            Err(_) => break,
            Ok(Token::Delim('!')) => {
                let value = parser.slice_from(start).strip_suffix('!');
                let closes = parser
                    .try_parse(|input| {
                        input.expect_ident_matching("important")?;
                        input.expect_exhausted()
                    })
                    .is_ok();
                if closes {
                    end = value;
                    break;
                }
            }
            Ok(_) => {}
        }
    }
    let text = end.unwrap_or_else(|| parser.slice_from(start)).trim();
    let scan = scan_text(text);
    Raw {
        text,
        important: end.is_some(),
        scan,
    }
}

pub(crate) fn scan_text(text: &str) -> Scan {
    let mut input = ParserInput::new(text);
    let mut parser = Parser::new(&mut input);
    let mut scan = Scan::default();
    walk(&mut parser, 0, false, &mut scan);
    scan
}

#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "cssparser's Token is an outside enum with many variants that carry no meaning here"
)]
fn walk(parser: &mut Parser<'_, '_>, depth: usize, in_math: bool, scan: &mut Scan) {
    loop {
        let Ok(token) = parser.next_including_whitespace().cloned() else {
            return;
        };
        match token {
            Token::Function(name) => {
                let is_var = name.eq_ignore_ascii_case("var");
                scan.has_var |= is_var;
                let math = depth == 0 && super::calc::function(&name).is_some();
                if math && scan.math == MathTokens::Absent {
                    scan.math = MathTokens::Present;
                }
                descend(parser, depth, scan, is_var, in_math || math);
            }
            Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => {
                descend(parser, depth, scan, false, in_math);
            }
            Token::BadString(_)
            | Token::BadUrl(_)
            | Token::CloseParenthesis
            | Token::CloseSquareBracket
            | Token::CloseCurlyBracket => scan.unusable = true,
            Token::Percentage { .. } if in_math => scan.math = MathTokens::Percentage,
            Token::Semicolon | Token::Delim('!') if depth == 0 => scan.unusable = true,
            _ => {}
        }
    }
}

fn descend(
    parser: &mut Parser<'_, '_>,
    depth: usize,
    scan: &mut Scan,
    is_var: bool,
    in_math: bool,
) {
    if depth >= MAX_NESTING {
        scan.unusable = true;
        return;
    }
    let walked: Result<(), cssparser::ParseError<'_, ()>> = parser.parse_nested_block(|inner| {
        if is_var && !var_head_is_valid(inner) {
            scan.unusable = true;
        }
        walk(inner, depth + 1, in_math, scan);
        Ok(())
    });

    debug_assert!(walked.is_ok());
}

fn var_head_is_valid(inner: &mut Parser<'_, '_>) -> bool {
    let named =
        matches!(inner.next(), Ok(Token::Ident(name)) if name.starts_with("--") && name.len() >= 3);
    named && matches!(inner.next(), Err(_) | Ok(Token::Comma))
}
