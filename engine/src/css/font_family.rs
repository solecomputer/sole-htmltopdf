use super::contracts::Property;
use super::declarations::Outcome;

pub(super) fn parse(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    let start = parser.state();
    if let Some(keyword) = lone_identifier(parser) {
        match keyword.as_str() {
            "inherit" | "unset" => return Outcome::Value(Property::FontFamilyOfParent),
            "initial" => {
                return Outcome::Value(Property::FontFamily {
                    names: std::sync::Arc::from([]),
                    fallback: crate::contracts::FontFamily::Times,
                });
            }
            "revert" | "revert-layer" => {
                return Outcome::Refused(format!("font-family: {keyword}"));
            }
            _ => {}
        }
    }
    parser.reset(&start);
    let Ok(families) = family_list(parser) else {
        return Outcome::Malformed;
    };

    let fallback = families
        .iter()
        .find_map(|name| crate::metrics::family_named(name))
        .unwrap_or(crate::contracts::FontFamily::Times);
    Outcome::Value(Property::FontFamily {
        names: families.into(),
        fallback,
    })
}

fn lone_identifier(parser: &mut cssparser::Parser<'_, '_>) -> Option<String> {
    let word = parser.expect_ident().ok()?.to_ascii_lowercase();
    let after = parser.state();
    let alone = matches!(parser.next(), Err(_) | Ok(cssparser::Token::Delim('!')));
    parser.reset(&after);
    alone.then_some(word)
}

fn family_list(parser: &mut cssparser::Parser<'_, '_>) -> Result<Vec<String>, ()> {
    let mut families = Vec::new();
    loop {
        let mut name = String::new();
        let mut quoted = false;
        loop {
            let start = parser.state();
            let part = match parser.next() {
                Ok(cssparser::Token::Ident(ident)) => ident.to_ascii_lowercase(),
                Ok(cssparser::Token::QuotedString(text)) => {
                    quoted = true;
                    text.to_ascii_lowercase()
                }

                _ => {
                    parser.reset(&start);
                    break;
                }
            };
            if !name.is_empty() {
                name.push(' ');
            }
            name.push_str(&part);
        }
        let keyword = matches!(
            name.as_str(),
            "inherit" | "initial" | "unset" | "revert" | "revert-layer"
        );
        if name.is_empty() || (keyword && !quoted) {
            return Err(());
        }
        families.push(name);

        if parser.try_parse(cssparser::Parser::expect_comma).is_err() {
            break;
        }
    }
    Ok(families)
}
