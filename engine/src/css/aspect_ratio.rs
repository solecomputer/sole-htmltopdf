use super::contracts::Property;
use super::declarations::Outcome;
use crate::contracts::AspectRatio;

pub(super) fn value_of(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Option<Outcome> {
    if name != "aspect-ratio" {
        return None;
    }
    Some(match read(parser) {
        Ok(ratio) => Outcome::Value(Property::AspectRatio(ratio)),
        Err(()) => Outcome::Malformed,
    })
}

fn read(parser: &mut cssparser::Parser<'_, '_>) -> Result<Option<AspectRatio>, ()> {
    let mut auto = false;
    let mut ratio: Option<AspectRatio> = None;
    for _ in 0..2 {
        if parser.is_exhausted() {
            break;
        }
        if let Ok(word) = parser.try_parse(|p| p.expect_ident().map(|w| w.to_ascii_lowercase())) {
            match word.as_str() {
                "auto" if !auto => auto = true,
                "initial" | "unset" if !auto && ratio.is_none() => {
                    return parser.is_exhausted().then_some(None).ok_or(());
                }
                _ => return Err(()),
            }
        } else if ratio.is_none() {
            ratio = Some(number_pair(parser).ok_or(())?);
        } else {
            return Err(());
        }
    }
    let exhausted = parser.is_exhausted();
    (exhausted && (auto || ratio.is_some()))
        .then_some(ratio)
        .ok_or(())
}

fn number(parser: &mut cssparser::Parser<'_, '_>) -> Option<f32> {
    match parser.next().ok()? {
        cssparser::Token::Number { value, .. } => Some(*value),
        cssparser::Token::Ident(_)
        | cssparser::Token::AtKeyword(_)
        | cssparser::Token::Hash(_)
        | cssparser::Token::IDHash(_)
        | cssparser::Token::QuotedString(_)
        | cssparser::Token::UnquotedUrl(_)
        | cssparser::Token::Delim(_)
        | cssparser::Token::Percentage { .. }
        | cssparser::Token::Dimension { .. }
        | cssparser::Token::WhiteSpace(_)
        | cssparser::Token::Comment(_)
        | cssparser::Token::Colon
        | cssparser::Token::Semicolon
        | cssparser::Token::Comma
        | cssparser::Token::IncludeMatch
        | cssparser::Token::DashMatch
        | cssparser::Token::PrefixMatch
        | cssparser::Token::SuffixMatch
        | cssparser::Token::SubstringMatch
        | cssparser::Token::CDO
        | cssparser::Token::CDC
        | cssparser::Token::Function(_)
        | cssparser::Token::ParenthesisBlock
        | cssparser::Token::SquareBracketBlock
        | cssparser::Token::CurlyBracketBlock
        | cssparser::Token::BadUrl(_)
        | cssparser::Token::BadString(_)
        | cssparser::Token::CloseParenthesis
        | cssparser::Token::CloseSquareBracket
        | cssparser::Token::CloseCurlyBracket => None,
    }
}

fn number_pair(parser: &mut cssparser::Parser<'_, '_>) -> Option<AspectRatio> {
    let width = number(parser)?;
    let height = if parser.try_parse(|p| p.expect_delim('/')).is_ok() {
        number(parser)?
    } else {
        1.0
    };
    AspectRatio::try_new(width, height)
}
