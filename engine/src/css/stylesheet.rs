use super::contracts::{Origin, Parsed, Rule, Sheet, SheetSyntax, StylesheetContext};
use super::declarations::parse_declarations;
use super::scan::{find_raw_delimiter, matching_brace, matching_raw_brace, without_comments};
use cssparser::{Parser, ParserInput, Token};
use std::borrow::Cow;

#[allow(
    clippy::too_many_lines,
    reason = "one iterative frame walk keeps structural consumption and conditional admission together"
)]
pub(crate) fn parse_sheet(source: &str, context: &StylesheetContext) -> Sheet {
    let mut sheet = Sheet::default();
    let origin = context.origin();
    let medium = context.environment();
    let syntax = context.syntax();
    let source = match syntax {
        SheetSyntax::RetainedTypeOnly => Cow::Owned(without_comments(source)),
        SheetSyntax::OriginalTypeOnly | SheetSyntax::OriginalResolution => Cow::Borrowed(source),
    };

    let mut stack: Vec<Frame> = vec![Frame {
        rest: source.as_ref(),
        admitted: true,
    }];

    while let Some(frame) = stack.last_mut() {
        let chunk = if origin == Origin::User {
            user_chunk(frame.rest)
        } else {
            retained_chunk(frame.rest, syntax)
        };
        let (raw_prelude, block, rest) = match chunk {
            Chunk::Statement { prelude, rest } => {
                if origin != Origin::User || frame.admitted {
                    sheet.refused_selectors.record(prelude.trim());
                }
                frame.rest = rest;
                continue;
            }
            Chunk::Trailing(trailing) => {
                let cleaned = without_comments(trailing);
                if origin == Origin::User && frame.admitted && cleaned.trim_start().starts_with('@')
                {
                    sheet.refused_selectors.record(trailing.trim());
                }
                stack.pop();
                continue;
            }
            Chunk::Unterminated => {
                sheet.unterminated = true;
                stack.pop();
                continue;
            }
            Chunk::Block {
                prelude,
                body,
                rest,
            } => (prelude, body, rest),
        };
        let cleaned = without_comments(raw_prelude);
        let prelude = cleaned.trim();
        let admitted = frame.admitted;
        frame.rest = rest;

        if prelude.starts_with('@') {
            if origin == Origin::User {
                match user_at_rule(raw_prelude) {
                    UserAtRule::Page => {
                        if admitted {
                            sheet.user_at_rules.record("@page");
                        }
                        continue;
                    }
                    UserAtRule::FontFace => {
                        if admitted {
                            sheet.user_at_rules.record("@font-face");
                        }
                        continue;
                    }
                    UserAtRule::Other => {
                        if admitted {
                            sheet.refused_selectors.record(raw_prelude.trim());
                        }
                        continue;
                    }
                    UserAtRule::Media => {}
                }
            }
            let name = prelude.trim_start_matches('@').trim();
            if name.eq_ignore_ascii_case("font-face") {
                if !admitted {
                    continue;
                }
                append_font_face(&mut sheet, &without_comments(block));
                continue;
            }

            if name.eq_ignore_ascii_case("page") {
                if !admitted {
                    continue;
                }
                append_page(&mut sheet, &without_comments(block));
                continue;
            }
            if is_page_selector(name) {
                if admitted {
                    sheet.page_selectors.record(prelude);
                }
                continue;
            }

            let end = name
                .find(|c: char| c.is_whitespace() || c == '(')
                .unwrap_or(name.len());
            let (head, list) = name.split_at(end);
            let media_list = match syntax {
                SheetSyntax::OriginalResolution => {
                    original_media_list(raw_prelude).map(Cow::Borrowed)
                }
                SheetSyntax::OriginalTypeOnly => original_media_list(raw_prelude)
                    .map(|value| Cow::Owned(without_comments(value))),
                SheetSyntax::RetainedTypeOnly => head
                    .eq_ignore_ascii_case("media")
                    .then_some(Cow::Borrowed(list)),
            };
            if let Some(list) = media_list {
                let inner = admitted
                    && super::media::admits(
                        list.as_ref(),
                        medium,
                        &mut sheet.media_unsupported,
                        &mut sheet.media_malformed,
                    ) == super::media::Admits::Yes;

                if origin == Origin::User && !inner {
                    continue;
                }
                if stack.len() >= MAX_GROUPING_DEPTH {
                    sheet.media_too_deep = sheet.media_too_deep.saturating_add(1);
                    continue;
                }
                stack.push(Frame {
                    rest: block,
                    admitted: inner,
                });
                continue;
            }

            sheet.refused_selectors.record(prelude);
            continue;
        }

        if !admitted {
            continue;
        }

        append_rule(&mut sheet, prelude, block, origin);
    }
    sheet
}

enum Chunk<'a> {
    Block {
        prelude: &'a str,
        body: &'a str,
        rest: &'a str,
    },
    Statement {
        prelude: Cow<'a, str>,
        rest: &'a str,
    },
    Trailing(&'a str),
    Unterminated,
}

#[must_use]
fn user_chunk(source: &str) -> Chunk<'_> {
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    let mut at_rule = None;
    while let Ok(token) = parser.next_including_whitespace_and_comments() {
        if !matches!(token, Token::WhiteSpace(_) | Token::Comment(_)) && at_rule.is_none() {
            at_rule = Some(matches!(token, Token::AtKeyword(_) | Token::Delim('@')));
        }

        let statement = matches!(token, Token::Semicolon) && at_rule == Some(true);
        let block = matches!(token, Token::CurlyBracketBlock);
        if !statement && !block {
            continue;
        }
        let end = parser.position().byte_index();

        let Some(start) = end.checked_sub(1) else {
            return Chunk::Unterminated;
        };
        let Some(prelude) = source.get(..start) else {
            return Chunk::Unterminated;
        };
        if statement {
            let Some(rest) = source.get(end..) else {
                return Chunk::Unterminated;
            };
            return Chunk::Statement {
                prelude: Cow::Borrowed(prelude),
                rest,
            };
        }

        let inner_end = parser.parse_nested_block::<_, _, ()>(|inner| {
            while inner.next_including_whitespace_and_comments().is_ok() {}
            Ok(inner.position().byte_index())
        });
        let Ok(inner_end) = inner_end else {
            return Chunk::Unterminated;
        };
        let after = parser.position().byte_index();

        if source.get(inner_end..after) != Some("}") {
            return Chunk::Unterminated;
        }
        let (Some(body), Some(rest)) = (source.get(end..inner_end), source.get(after..)) else {
            return Chunk::Unterminated;
        };
        return Chunk::Block {
            prelude,
            body,
            rest,
        };
    }
    Chunk::Trailing(source)
}

#[must_use]
fn retained_chunk(source: &str, syntax: SheetSyntax) -> Chunk<'_> {
    let open = match syntax {
        SheetSyntax::RetainedTypeOnly => source.find('{'),
        SheetSyntax::OriginalTypeOnly | SheetSyntax::OriginalResolution => {
            find_raw_delimiter(source, '{')
        }
    };
    let Some(open) = open else {
        return Chunk::Trailing("");
    };
    let (prelude, tail) = source.split_at(open);
    if let Some((statement, rest)) = statement_before_block(prelude, source, syntax) {
        return Chunk::Statement {
            prelude: Cow::Owned(statement),
            rest,
        };
    }
    let Some(close) = block_end(tail, syntax) else {
        return Chunk::Unterminated;
    };
    let (Some(body), Some(rest)) = (tail.get(1..close), tail.get(close + 1..)) else {
        return Chunk::Unterminated;
    };
    Chunk::Block {
        prelude,
        body,
        rest,
    }
}

#[must_use]
fn block_end(source: &str, syntax: SheetSyntax) -> Option<usize> {
    match syntax {
        SheetSyntax::RetainedTypeOnly => matching_brace(source),
        SheetSyntax::OriginalTypeOnly | SheetSyntax::OriginalResolution => {
            matching_raw_brace(source)
        }
    }
}

#[must_use]
fn statement_before_block<'a>(
    prelude: &str,
    source: &'a str,
    syntax: SheetSyntax,
) -> Option<(String, &'a str)> {
    let semicolon = match syntax {
        SheetSyntax::RetainedTypeOnly => prelude.find(';'),
        SheetSyntax::OriginalTypeOnly | SheetSyntax::OriginalResolution => {
            find_raw_delimiter(prelude, ';')
        }
    }?;
    let (statement, _) = prelude.split_at(semicolon);
    let statement = without_comments(statement);
    if !statement.trim_start().starts_with('@') {
        return None;
    }
    Some((
        statement.trim().to_owned(),
        source.get(semicolon.checked_add(1)?..)?,
    ))
}

enum UserAtRule {
    FontFace,
    Media,
    Other,
    Page,
}

#[must_use]
fn user_at_rule(source: &str) -> UserAtRule {
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    match parser.next() {
        Ok(Token::AtKeyword(name)) if name.eq_ignore_ascii_case("page") => UserAtRule::Page,
        Ok(Token::AtKeyword(name)) if name.eq_ignore_ascii_case("font-face") => {
            UserAtRule::FontFace
        }
        Ok(Token::AtKeyword(name)) if name.eq_ignore_ascii_case("media") => UserAtRule::Media,

        _ => UserAtRule::Other,
    }
}

fn append_rule(sheet: &mut Sheet, prelude: &str, block: &str, origin: Origin) {
    match crate::selector::parse_list(prelude) {
        Ok(selectors) => {
            let Parsed {
                declarations,
                unsupported,
                malformed,
                translated,
            } = parse_declarations(&without_comments(block));
            sheet.unsupported.merge(&unsupported);
            sheet.malformed.merge(&malformed);
            sheet.translated.merge(&translated);
            sheet.rules.push(Rule {
                origin,
                selectors,
                declarations,
            });
        }
        Err(()) => sheet.refused_selectors.record(prelude),
    }
}

#[must_use]
fn original_media_list(source: &str) -> Option<&str> {
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    if !matches!(parser.next(), Ok(Token::AtKeyword(name)) if name.eq_ignore_ascii_case("media")) {
        return None;
    }
    source.get(parser.position().byte_index()..)
}

fn append_font_face(sheet: &mut Sheet, block: &str) {
    match super::font_face::parse(block) {
        super::font_face::ParsedFace::Rule(face, unsupported) => {
            sheet.font_faces.push(face);
            for what in unsupported {
                sheet.unsupported.record(&what);
            }
        }
        super::font_face::ParsedFace::Malformed => sheet.malformed.record("@font-face"),
        super::font_face::ParsedFace::Unsupported(what) => {
            sheet.unsupported.record(&what);
        }
    }
}

fn append_page(sheet: &mut Sheet, block: &str) {
    let rules = super::page::parse_page_block(block);

    super::page::merge_furniture(&mut sheet.page.furniture, rules.furniture);
    sheet.page.author.merge(rules.author);
    sheet.unsupported.merge(&rules.unsupported);
    sheet.malformed.merge(&rules.malformed);
    sheet.page.seen = true;
    sheet.page.refused.merge(&rules.refused);
    sheet.page.translated.merge(&rules.translated);
}

fn is_page_selector(name: &str) -> bool {
    name.get(..4)
        .is_some_and(|head| head.eq_ignore_ascii_case("page"))
        && name
            .get(4..)
            .is_some_and(|tail| tail.starts_with(char::is_whitespace) || tail.starts_with(':'))
}

struct Frame<'a> {
    rest: &'a str,
    admitted: bool,
}

const MAX_GROUPING_DEPTH: usize = 32;
