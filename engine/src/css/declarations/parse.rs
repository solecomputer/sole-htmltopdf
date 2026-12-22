use cssparser::{DeclarationParser, ParserInput, RuleBodyItemParser, RuleBodyParser};

use super::super::border;
use super::super::contracts::{
    BACKGROUND_NAMING, BackgroundValue, COLOR_NAMING, Declared, MAX_LENGTH_POINTS,
    NORMAL_LINE_HEIGHT, Parsed, Property,
};
use super::{EdgeError, parse_edges, parse_margin_edges};
use crate::contracts::MAX_COLUMN_COUNT;
use crate::contracts::{FontStyle, TextAlign};

pub(crate) fn parse_declarations(source: &str, rules: crate::contracts::BoxWidthRules) -> Parsed {
    parse_declarations_in(source, None, rules)
}

pub(crate) fn parse_declarations_in(
    source: &str,
    base: Option<&std::path::Path>,
    rules: crate::contracts::BoxWidthRules,
) -> Parsed {
    let mut collector = Collector {
        parsed: Parsed::default(),
        base: base.map(std::path::Path::to_path_buf),
        rules,
    };
    let malformed = drive_declarations(source, &mut collector);

    let mut parsed = collector.parsed;
    for _ in 0..malformed {
        parsed.malformed.record("<unparsable declaration>");
    }
    parsed
}

pub(crate) fn drive_declarations<'i, P>(source: &'i str, collector: &mut P) -> usize
where
    P: DeclarationParser<'i, Declaration = (), Error = ()>
        + cssparser::AtRuleParser<'i, Prelude = (), AtRule = (), Error = ()>
        + cssparser::QualifiedRuleParser<'i, Prelude = (), QualifiedRule = (), Error = ()>
        + RuleBodyItemParser<'i, (), ()>,
{
    let mut input = ParserInput::new(source);
    let mut parser = cssparser::Parser::new(&mut input);
    let mut malformed = 0_usize;
    for result in RuleBodyParser::new(&mut parser, collector) {
        if result.is_err() {
            malformed = malformed.saturating_add(1);
        }
    }
    malformed
}

pub(crate) fn finish_declaration<'i>(
    parser: &mut cssparser::Parser<'i, '_>,
) -> Result<bool, cssparser::ParseError<'i, ()>> {
    let important = take_important(parser);
    if parser.is_exhausted() {
        Ok(important)
    } else {
        Err(parser.new_custom_error::<(), ()>(()))
    }
}

struct Collector {
    parsed: Parsed,

    base: Option<std::path::PathBuf>,

    rules: crate::contracts::BoxWidthRules,
}

impl<'i> DeclarationParser<'i> for Collector {
    type Declaration = ();
    type Error = ();

    fn parse_value<'t>(
        &mut self,
        name: cssparser::CowRcStr<'i>,
        parser: &mut cssparser::Parser<'i, 't>,
        _declaration_start: &cssparser::ParserState,
    ) -> Result<(), cssparser::ParseError<'i, ()>> {
        let lowered = name.to_ascii_lowercase();

        self.parsed.names.push(lowered.clone());
        match value_of(&lowered, parser, self.base.as_deref(), self.rules) {
            Outcome::Value(property) => {
                let important = finish_declaration(parser)?;
                self.parsed.declarations.push(Declared {
                    property,
                    important,
                });
                Ok(())
            }

            Outcome::Refused(what) => {
                self.parsed.unsupported.record(&what);
                while parser.next().is_ok() {}
                Ok(())
            }

            Outcome::Unknown => {
                self.parsed.unsupported.record(&lowered);
                while parser.next().is_ok() {}
                Ok(())
            }

            Outcome::Translated { property, what } => {
                let important = finish_declaration(parser)?;
                self.parsed.translated.record(&what);
                self.parsed.declarations.push(Declared {
                    property,
                    important,
                });
                Ok(())
            }

            Outcome::Malformed => Err(parser.new_custom_error::<(), ()>(())),
        }
    }
}

pub(crate) enum Outcome {
    Value(Property),

    Refused(String),

    Unknown,

    Malformed,

    Translated { property: Property, what: String },
}

#[allow(
    clippy::too_many_lines,
    reason = "the declaration dispatcher is exhaustive over the supported property vocabulary; splitting it would create a second routing table"
)]
fn value_of(
    name: &str,
    parser: &mut cssparser::Parser<'_, '_>,
    base: Option<&std::path::Path>,
    rules: crate::contracts::BoxWidthRules,
) -> Outcome {
    if let Some((sides, component)) = border::addresses(name) {
        return match border::parse(sides, component, parser) {
            border::Parsed::Update(update) => Outcome::Value(Property::Border(update)),
            border::Parsed::Translated { update, what } => Outcome::Translated {
                property: Property::Border(update),
                what,
            },
            border::Parsed::Refused(what) => Outcome::Refused(what),
            border::Parsed::Malformed => Outcome::Malformed,
        };
    }
    if let Some(outcome) = super::super::flex::value_of(name, parser) {
        return outcome;
    }
    if let Some(outcome) = super::super::sides::value_of(name, parser, rules) {
        return outcome;
    }
    if let Some(outcome) = super::super::lists::value_of(name, parser, base)
        .or_else(|| super::super::decoration::value_of(name, parser))
        .or_else(|| super::super::white_space::value_of(name, parser))
        .or_else(|| super::super::max_width::value_of(name, parser))
        .or_else(|| super::super::min_width::value_of(name, parser))
        .or_else(|| super::super::table::value_of(name, parser))
    {
        return outcome;
    }
    if name.contains("break-") {
        let value = keyword(parser);
        if let Some(outcome) = super::super::breaks::value_of(name, value.as_deref()) {
            return outcome;
        }
        return Outcome::Unknown;
    }
    match name {
        "orphans" => super::super::breaks::line_count(name, parser, Property::Orphans),
        "widows" => super::super::breaks::line_count(name, parser, Property::Widows),
        "font-size" => match parse_font_size(parser) {
            Ok(size) => Outcome::Value(Property::FontSize(size)),
            Err(()) => Outcome::Malformed,
        },
        "margin" => match rules {
            crate::contracts::BoxWidthRules::Refused => match parse_edges(parser) {
                Ok(edges) => Outcome::Value(Property::Margin(
                    crate::contracts::MarginEdges::from_lengths(edges),
                )),

                Err(EdgeError::Auto) => Outcome::Refused("margin: auto".to_owned()),
                Err(EdgeError::Malformed) => Outcome::Malformed,
            },
            crate::contracts::BoxWidthRules::Admitted => match parse_margin_edges(parser) {
                Ok(edges) => Outcome::Value(Property::Margin(edges)),
                Err(()) => Outcome::Malformed,
            },
        },
        "width" => match parse_width(parser) {
            Ok(width) => Outcome::Value(Property::Width(width)),
            Err(()) => Outcome::Malformed,
        },

        "height" => match parse_width(parser) {
            Ok(height) => Outcome::Value(Property::Height(height)),
            Err(()) => Outcome::Malformed,
        },
        "box-sizing" => match keyword(parser).as_deref() {
            Some("content-box") => {
                Outcome::Value(Property::BoxSizing(crate::contracts::BoxSizing::ContentBox))
            }
            Some("border-box") => {
                Outcome::Value(Property::BoxSizing(crate::contracts::BoxSizing::BorderBox))
            }
            _ => Outcome::Malformed,
        },
        "column-count" => match parse_column_count(parser) {
            Ok(Some(count)) if count > MAX_COLUMN_COUNT => Outcome::Translated {
                property: Property::ColumnCount(Some(MAX_COLUMN_COUNT)),
                what: format!("column-count: {count} clamped to {MAX_COLUMN_COUNT}"),
            },
            Ok(count) => Outcome::Value(Property::ColumnCount(count)),
            Err(()) => Outcome::Malformed,
        },
        "column-width" => column_width_outcome(parser),
        "columns" => columns_outcome(parser),
        "line-height" => match parse_line_height(parser) {
            Ok(spacing) => Outcome::Value(Property::LineHeight(spacing)),
            Err(()) => Outcome::Malformed,
        },
        "padding" => match parse_edges(parser) {
            Ok(edges) => Outcome::Value(Property::Padding(edges)),

            Err(_) => Outcome::Malformed,
        },
        "display" => match keyword(parser).as_deref() {
            Some("none") => Outcome::Value(Property::DisplayNone),
            Some("list-item") => Outcome::Value(Property::DisplayListItem),
            Some("block" | "flow-root") => {
                Outcome::Value(Property::Display(crate::contracts::Display::Block))
            }
            Some("inline") => Outcome::Value(Property::Display(crate::contracts::Display::Inline)),
            Some("inline-block") => {
                Outcome::Value(Property::Display(crate::contracts::Display::InlineBlock))
            }
            Some("flex") => Outcome::Value(Property::Display(crate::contracts::Display::Flex)),
            Some("inline-flex") => {
                Outcome::Value(Property::Display(crate::contracts::Display::InlineFlex))
            }
            Some("-webkit-box" | "-webkit-flex" | "-ms-flexbox") => {
                Outcome::Refused("display: legacy flex dialect".to_owned())
            }

            Some("table" | "inline-table") => {
                Outcome::Value(Property::Display(crate::contracts::Display::Table))
            }
            Some("table-row-group" | "table-header-group" | "table-footer-group") => {
                Outcome::Value(Property::Display(crate::contracts::Display::RowGroup))
            }
            Some("table-row") => Outcome::Value(Property::Display(crate::contracts::Display::Row)),
            Some("table-cell") => {
                Outcome::Value(Property::Display(crate::contracts::Display::Cell))
            }
            Some("table-column-group") => {
                Outcome::Value(Property::Display(crate::contracts::Display::ColumnGroup))
            }
            Some("table-column") => {
                Outcome::Value(Property::Display(crate::contracts::Display::Column))
            }
            _ => Outcome::Malformed,
        },
        "text-align" => match keyword(parser).as_deref() {
            Some("left" | "start") => Outcome::Value(Property::TextAlign(TextAlign::Left)),
            Some("right" | "end") => Outcome::Value(Property::TextAlign(TextAlign::Right)),
            Some("center") => Outcome::Value(Property::TextAlign(TextAlign::Center)),
            Some("justify") => Outcome::Value(Property::TextAlign(TextAlign::Justify)),
            _ => Outcome::Malformed,
        },
        "font-family" => super::super::font_family::parse(parser),
        "font-weight" => match parse_font_weight(parser) {
            Ok(weight) => Outcome::Value(Property::FontWeight(weight)),
            Err(()) => Outcome::Malformed,
        },
        "font-style" => match keyword(parser).as_deref() {
            Some("normal") => Outcome::Value(Property::FontStyle(FontStyle::Normal)),

            Some("italic" | "oblique") => Outcome::Value(Property::FontStyle(FontStyle::Italic)),
            _ => Outcome::Malformed,
        },
        "background" | "background-image" | "background-color" => background(name, parser),
        "color" => match border::colour(parser, COLOR_NAMING) {
            border::Colour::Used(specified) => Outcome::Value(Property::Color(specified)),
            border::Colour::Refused(what) => Outcome::Refused(what),
            border::Colour::Malformed => Outcome::Malformed,
        },
        _ => Outcome::Unknown,
    }
}

pub(crate) fn keyword(parser: &mut cssparser::Parser<'_, '_>) -> Option<String> {
    parser.expect_ident().ok().map(|i| i.to_ascii_lowercase())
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

pub(crate) fn parse_length_value(
    parser: &mut cssparser::Parser<'_, '_>,
) -> Result<crate::contracts::Spacing, cssparser::ParseError<'static, ()>> {
    let token = parser.next().map_err(|_| cssparser::ParseError {
        kind: cssparser::ParseErrorKind::Custom(()),
        location: cssparser::SourceLocation { line: 0, column: 0 },
    })?;
    let fail = || cssparser::ParseError {
        kind: cssparser::ParseErrorKind::Custom(()),
        location: cssparser::SourceLocation { line: 0, column: 0 },
    };

    let spacing = if let cssparser::Token::Dimension { value, unit, .. } = token {
        match unit.to_ascii_lowercase().as_str() {
            "em" if value.abs() <= MAX_LENGTH_POINTS => {
                return Ok(crate::contracts::Spacing::em(*value));
            }
            "pt" => *value,
            "px" => *value * 72.0 / 96.0,
            "in" => *value * 72.0,
            "cm" => *value * 72.0 / 2.54,
            "mm" => *value * 72.0 / 25.4,
            _ => return Err(fail()),
        }
    } else if matches!(token, cssparser::Token::Number { value, .. } if *value == 0.0) {
        0.0
    } else {
        return Err(fail());
    };

    if spacing.is_finite() && spacing.abs() <= MAX_LENGTH_POINTS {
        Ok(crate::contracts::Spacing::points(spacing))
    } else {
        Err(fail())
    }
}

fn take_important(parser: &mut cssparser::Parser<'_, '_>) -> bool {
    parser
        .try_parse(|input| {
            input.expect_delim('!')?;
            input.expect_ident_matching("important")
        })
        .is_ok()
}

fn parse_font_size(
    parser: &mut cssparser::Parser<'_, '_>,
) -> Result<crate::contracts::Spacing, ()> {
    use crate::contracts::Spacing;
    if let Ok(percentage) = parser.try_parse(cssparser::Parser::expect_percentage) {
        if percentage.abs() > MAX_LENGTH_POINTS {
            return Err(());
        }
        return Ok(Spacing::em(percentage));
    }
    let token = parser.next().map_err(|_| ())?.clone();
    let cssparser::Token::Dimension { value, unit, .. } = token else {
        return Err(());
    };
    let points = match unit.to_ascii_lowercase().as_str() {
        "pt" => value,

        "px" => value * 72.0 / 96.0,
        "in" => value * 72.0,
        "cm" => value * 72.0 / 2.54,
        "mm" => value * 72.0 / 25.4,

        "em" if value.abs() <= MAX_LENGTH_POINTS => return Ok(Spacing::em(value)),
        _ => return Err(()),
    };
    if points.is_finite() && points.abs() <= MAX_LENGTH_POINTS {
        Ok(Spacing::points(points))
    } else {
        Err(())
    }
}

pub(crate) fn parse_width(
    parser: &mut cssparser::Parser<'_, '_>,
) -> Result<crate::contracts::Width, ()> {
    use crate::contracts::Width;
    if parser
        .try_parse(|p| p.expect_ident_matching("auto"))
        .is_ok()
    {
        return Ok(Width::Auto);
    }
    if let Ok(percentage) = parser.try_parse(cssparser::Parser::expect_percentage) {
        if percentage < 0.0 {
            return Err(());
        }
        return Ok(Width::Percent(percentage));
    }
    let spacing = parser.try_parse(parse_length_value).map_err(|_| ())?;
    if spacing.points < 0.0 || spacing.em < 0.0 {
        return Err(());
    }
    Ok(Width::Fixed(spacing))
}

fn parse_column_count(parser: &mut cssparser::Parser<'_, '_>) -> Result<Option<u32>, ()> {
    if parser
        .try_parse(|p| p.expect_ident_matching("auto"))
        .is_ok()
    {
        return Ok(None);
    }
    parse_count_integer(parser).map(Some)
}

fn parse_count_integer(parser: &mut cssparser::Parser<'_, '_>) -> Result<u32, ()> {
    let number = parser.expect_integer().map_err(|_| ())?;
    u32::try_from(number)
        .ok()
        .filter(|count| *count >= 1)
        .ok_or(())
}

fn is_zero_length(spacing: crate::contracts::Spacing) -> bool {
    spacing.points == 0.0 && spacing.em == 0.0
}

fn column_width_outcome(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    use crate::contracts::Width;
    match parse_width(parser) {
        Ok(Width::Auto) => Outcome::Value(Property::ColumnWidth(None)),
        Ok(Width::Fixed(spacing)) if is_zero_length(spacing) => Outcome::Translated {
            property: Property::ColumnWidth(None),
            what: "column-width: 0 is not a width; it is ignored".to_owned(),
        },
        Ok(Width::Fixed(spacing)) => Outcome::Value(Property::ColumnWidth(Some(spacing))),
        Ok(Width::Percent(_)) => Outcome::Refused("column-width: percentage".to_owned()),
        Err(()) => Outcome::Malformed,
    }
}

fn columns_outcome(parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    use crate::contracts::Width;
    let mut count: Option<u32> = None;
    let mut count_given = false;
    let mut width: Option<crate::contracts::Spacing> = None;
    let mut width_given = false;
    let mut notes: Vec<String> = Vec::new();

    let mut parts = 0_u8;
    while !parser.is_exhausted() {
        if parts == 2 {
            return Outcome::Malformed;
        }
        parts += 1;
        if parser
            .try_parse(|p| p.expect_ident_matching("auto"))
            .is_ok()
        {
            continue;
        }
        if let Ok(value) = parser.try_parse(parse_count_integer) {
            if count_given {
                return Outcome::Malformed;
            }
            count_given = true;
            count = Some(value);
            continue;
        }
        let Ok(value) = parser.try_parse(parse_width) else {
            return Outcome::Malformed;
        };
        if width_given {
            return Outcome::Malformed;
        }
        width_given = true;
        match value {
            Width::Auto => {}
            Width::Percent(_) => {
                return Outcome::Refused("columns: percentage column-width".to_owned());
            }
            Width::Fixed(spacing) if is_zero_length(spacing) => {
                notes.push("column-width: 0 is not a width; it is ignored".to_owned());
            }
            Width::Fixed(spacing) => width = Some(spacing),
        }
    }

    if parts == 0 {
        return Outcome::Malformed;
    }
    let count = match count {
        Some(value) if value > MAX_COLUMN_COUNT => {
            notes.push(format!(
                "columns: column-count {value} clamped to {MAX_COLUMN_COUNT}"
            ));
            Some(MAX_COLUMN_COUNT)
        }
        other => other,
    };
    let property = Property::Columns(count, width);
    if notes.is_empty() {
        Outcome::Value(property)
    } else {
        Outcome::Translated {
            property,
            what: notes.join("; "),
        }
    }
}

fn parse_line_height(
    parser: &mut cssparser::Parser<'_, '_>,
) -> Result<crate::contracts::Spacing, ()> {
    use crate::contracts::Spacing;
    if parser
        .try_parse(|p| p.expect_ident_matching("normal"))
        .is_ok()
    {
        return Ok(Spacing::em(NORMAL_LINE_HEIGHT));
    }
    if let Ok(number) = parser.try_parse(cssparser::Parser::expect_number) {
        if number < 0.0 {
            return Err(());
        }
        return Ok(Spacing::em(number));
    }
    parser.try_parse(parse_length_value).map_err(|_| ())
}

fn parse_font_weight(
    parser: &mut cssparser::Parser<'_, '_>,
) -> Result<crate::contracts::FontWeight, ()> {
    use crate::contracts::FontWeight;
    let token = parser.next().map_err(|_| ())?.clone();

    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "foreign token enum; every non-matching token is equally not a weight"
    )]
    match token {
        cssparser::Token::Ident(ident) => match ident.to_ascii_lowercase().as_str() {
            "normal" => Ok(FontWeight::Normal),
            "bold" => Ok(FontWeight::Bold),
            _ => Err(()),
        },
        cssparser::Token::Number { value, .. } => {
            if (1.0..=1000.0).contains(&value) {
                Ok(if value >= 600.0 {
                    FontWeight::Bold
                } else {
                    FontWeight::Normal
                })
            } else {
                Err(())
            }
        }
        _ => Err(()),
    }
}

fn unhonourable(parser: &mut cssparser::Parser<'_, '_>, what: &str) -> Outcome {
    while parser.next().is_ok() {}
    Outcome::Value(Property::Background(BackgroundValue::Unhonourable(
        what.to_owned(),
    )))
}

fn background(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    match name {
        "background" => match parser.try_parse(|p| match border::colour(p, BACKGROUND_NAMING) {
            border::Colour::Used(specified) if p.is_exhausted() => Ok(specified),

            border::Colour::Used(_) | border::Colour::Refused(_) | border::Colour::Malformed => {
                Err(())
            }
        }) {
            Ok(specified) => {
                Outcome::Value(Property::Background(BackgroundValue::Colour(specified)))
            }
            Err(()) => unhonourable(parser, "background (shorthand)"),
        },
        "background-image" => unhonourable(parser, "background-image"),

        "background-color" => {
            match parser.try_parse(|p| p.expect_ident_matching("transparent").map_err(|_| ())) {
                Ok(()) => Outcome::Value(Property::Background(BackgroundValue::Transparent)),
                Err(()) => match border::colour(parser, BACKGROUND_NAMING) {
                    border::Colour::Used(specified) => {
                        Outcome::Value(Property::Background(BackgroundValue::Colour(specified)))
                    }

                    border::Colour::Refused(what) => {
                        Outcome::Value(Property::Background(BackgroundValue::Unhonourable(what)))
                    }
                    border::Colour::Malformed => Outcome::Malformed,
                },
            }
        }
        _ => Outcome::Unknown,
    }
}
