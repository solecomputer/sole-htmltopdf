use cssparser::{DeclarationParser, ParserInput, RuleBodyItemParser, RuleBodyParser};

use super::super::contracts::MathTokens;
use super::super::contracts::{
    BACKGROUND_NAMING, BackgroundValue, COLOR_NAMING, Declared, DeclaredLineHeight,
    MAX_LENGTH_POINTS, MathDeclaration, NORMAL_LINE_HEIGHT, Parsed, Property, Quantity,
    SpecifiedLength,
};
use super::super::{border, calc, custom};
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
        defer: true,
    };
    let malformed = drive_declarations(source, &mut collector);

    let mut parsed = collector.parsed;
    for _ in 0..malformed {
        parsed.malformed.record("<unparsable declaration>");
    }
    parsed
}

pub(crate) fn parse_substituted(
    name: &str,
    text: &str,
    base: Option<&std::path::Path>,
    rules: crate::contracts::BoxWidthRules,
) -> Parsed {
    let mut collector = Collector {
        parsed: Parsed::default(),
        base: base.map(std::path::Path::to_path_buf),
        rules,
        defer: false,
    };
    let mut input = ParserInput::new(text);
    let mut parser = cssparser::Parser::new(&mut input);
    let start = parser.state();
    if collector
        .parse_value(
            cssparser::CowRcStr::from(name.to_owned()),
            &mut parser,
            &start,
        )
        .is_err()
    {
        collector
            .parsed
            .malformed
            .record(&format!("{name}: not valid after var() substitution"));
    }
    collector.parsed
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

    defer: bool,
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
        if self.defer && name.starts_with("--") {
            return self.custom_property(&name, parser);
        }

        let lowered = super::super::logical_size::physical(&name.to_ascii_lowercase()).to_owned();

        self.parsed.names.push(lowered.clone());
        let state = parser.state();
        let raw = custom::read_raw(parser);
        if self.defer && raw.scan.has_var {
            return self.defer_declaration(lowered, &raw, parser);
        }

        let math = if raw.scan.math == MathTokens::Present && !lowered.starts_with("background") {
            MathDeclaration::read(&lowered, raw.text, self.rules)
        } else {
            None
        };
        let outcome = if let Some(math) = math {
            math
        } else {
            parser.reset(&state);
            value_of(&lowered, parser, self.base.as_deref(), self.rules)
        };

        let outcome = if raw.scan.math == MathTokens::Percentage
            && (matches!(outcome, Outcome::Malformed)
                || (matches!(outcome, Outcome::Value(_) | Outcome::Translated { .. })
                    && !super::super::colour_function::nothing_but_important_left(parser)))
        {
            Outcome::Refused(format!("{lowered}: percentage in CSS math"))
        } else {
            outcome
        };
        match outcome {
            Outcome::Value(property) => {
                let important = finish_declaration(parser)? || raw.important;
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
                if !super::super::inert::has_no_effect_on_paper(&lowered) {
                    self.parsed.unsupported.record(&lowered);
                }
                while parser.next().is_ok() {}
                Ok(())
            }

            Outcome::Translated { property, what } => {
                let important = finish_declaration(parser)? || raw.important;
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

impl Collector {
    fn custom_property<'i>(
        &mut self,
        name: &str,
        parser: &mut cssparser::Parser<'i, '_>,
    ) -> Result<(), cssparser::ParseError<'i, ()>> {
        let Some(custom_name) = crate::contracts::CustomName::try_new(name) else {
            return Err(parser.new_custom_error::<(), ()>(()));
        };
        self.parsed.names.push(name.to_owned());
        let raw = super::super::custom::read_raw(parser);
        let usable = !raw.scan.unusable && raw.text.len() <= super::super::custom::MAX_TEXT_BYTES;
        let value = if usable {
            crate::contracts::CustomValue::Text(std::sync::Arc::from(raw.text))
        } else {
            self.parsed.translated.record(&format!(
                "{name}: a value that cannot be used as a variable"
            ));
            crate::contracts::CustomValue::Invalid
        };
        self.parsed.declarations.push(Declared {
            property: Property::Custom {
                name: custom_name,
                value,
            },
            important: raw.important,
        });
        Ok(())
    }

    fn defer_declaration<'i>(
        &mut self,
        name: String,
        raw: &custom::Raw<'_>,
        parser: &cssparser::Parser<'i, '_>,
    ) -> Result<(), cssparser::ParseError<'i, ()>> {
        if raw.scan.unusable {
            return Err(parser.new_custom_error::<(), ()>(()));
        }
        if raw.text.len() > super::super::custom::MAX_TEXT_BYTES {
            self.parsed
                .unsupported
                .record(&format!("{name}: a value with var() over 16 KiB"));
            return Ok(());
        }
        self.parsed.declarations.push(Declared {
            property: Property::Deferred(crate::contracts::DeferredDeclaration {
                name,
                text: std::sync::Arc::from(raw.text),
                base: self.base.as_deref().map(std::sync::Arc::from),
            }),
            important: raw.important,
        });
        Ok(())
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
pub(crate) fn value_of(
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
    if let Some(outcome) = super::super::font_shorthand::value_of(name, parser) {
        return outcome;
    }
    if let Some(outcome) = super::super::radius::value_of(name, parser) {
        return outcome;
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
        .or_else(|| super::super::text_transform::value_of(name, parser))
        .or_else(|| super::super::visibility::value_of(name, parser))
        .or_else(|| super::super::object_position::value_of(name, parser, rules))
        .or_else(|| super::super::opacity::value_of(name, parser))
        .or_else(|| super::super::column_rule::value_of(name, parser))
        .or_else(|| super::super::text_indent::value_of(name, parser))
        .or_else(|| super::super::spacing_text::value_of(name, parser))
        .or_else(|| super::super::max_width::value_of(name, parser))
        .or_else(|| super::super::max_height::value_of(name, parser))
        .or_else(|| super::super::min_width::value_of(name, parser))
        .or_else(|| super::super::min_height::value_of(name, parser))
        .or_else(|| super::super::aspect_ratio::value_of(name, parser))
        .or_else(|| super::super::text_shadow::value_of(name, parser))
        .or_else(|| super::super::box_shadow::value_of(name, parser))
        .or_else(|| super::super::tab_size::value_of(name, parser))
        .or_else(|| super::super::word_wrap::value_of(name, parser, rules))
        .or_else(|| super::super::counters::value_of(name, parser))
        .or_else(|| super::super::quotes::value_of(name, parser))
        .or_else(|| super::super::small_caps::value_of(name, parser))
        .or_else(|| super::super::underline_offset::value_of(name, parser))
        .or_else(|| super::super::empty_cells::value_of(name, parser))
        .or_else(|| super::super::text_align_last::value_of(name, parser))
        .or_else(|| super::super::content::value_of(name, parser))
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
            Ok(edges) if ![edges.top, edges.right, edges.bottom, edges.left]
                .iter().any(|edge| edge.is_negative()) => {
                    Outcome::Value(Property::Padding(edges))
                }


            Ok(_) | Err(_) => Outcome::Malformed,
        },
        "object-fit" if rules == crate::contracts::BoxWidthRules::Admitted => {
            use crate::contracts::ObjectFit;
            let fit = match keyword(parser).as_deref() {
                Some("fill" | "initial" | "unset") => Some(ObjectFit::Fill),
                Some("contain") => Some(ObjectFit::Contain),
                Some("scale-down") => Some(ObjectFit::ScaleDown),
                Some("inherit") => None,
                Some(value @ ("cover" | "none")) => {
                    return Outcome::Refused(format!(
                        "object-fit: {value} requires clipping; default fill may stretch the picture"
                    ));
                }
                Some("revert" | "revert-layer") => return Outcome::Refused("object-fit: revert".to_owned()),
                Some(_) | None => return Outcome::Malformed,
            };
            Outcome::Value(Property::ObjectFit(fit))
        }
        "grid-template-columns" if rules == crate::contracts::BoxWidthRules::Admitted => {
            super::super::flex::grid_columns(parser)
        }
        "display" => match keyword(parser).as_deref() {


            Some("none") => Outcome::Value(Property::DisplayNone),
            Some("contents") => Outcome::Value(Property::DisplayContents),
            Some("list-item") => Outcome::Value(Property::DisplayListItem),
            Some("block" | "flow-root") => {
                Outcome::Value(Property::Display(crate::contracts::Display::Block))
            }
            Some("inline") => Outcome::Value(Property::Display(crate::contracts::Display::Inline)),
            Some("inline-block") => {
                Outcome::Value(Property::Display(crate::contracts::Display::InlineBlock))
            }
            Some("grid") if rules == crate::contracts::BoxWidthRules::Admitted => {


                Outcome::Translated {
                    property: Property::DisplayGrid,
                    what: "display: grid declared. Where applied, cards fill equal columns. With automatic repetition, minima may shrink to keep cards on the page. Rows stack for missing or narrow tracks, nested grids or rows taller than a page".to_owned(),
                }
            }
            Some("inline-grid") if rules == crate::contracts::BoxWidthRules::Admitted => {
                Outcome::Refused("display: inline-grid".to_owned())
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
            Some("match-parent") => Outcome::Value(Property::TextAlignMatchParent),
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
        "background" | "background-image" | "background-color" => background(name, parser, rules),
        "color" => match super::super::colour_function::translucent(parser) {
            Ok((colour, alpha)) => Outcome::Translated {
                property: Property::ColorTranslucent { colour, alpha },
                what: "color: a colour with alpha is drawn as the opaque colour it shows as over the surface behind the text".to_owned(),
            },
            Err(()) => match border::colour(parser, COLOR_NAMING) {
            border::Colour::Used(specified) => Outcome::Value(Property::Color(specified)),
            border::Colour::Refused(what) => Outcome::Refused(what),
            border::Colour::Malformed => Outcome::Malformed,
            },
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

fn math_length(
    name: &str,
    parser: &mut cssparser::Parser<'_, '_>,
) -> Option<crate::contracts::Spacing> {
    let Quantity::Length(SpecifiedLength::Linear(value)) =
        calc::parse_block(parser, calc::function(name)?).ok()?
    else {
        return None;
    };
    Some(value)
}

pub(crate) fn parse_length_value(
    parser: &mut cssparser::Parser<'_, '_>,
) -> Result<crate::contracts::Spacing, cssparser::ParseError<'static, ()>> {
    let fail = || cssparser::ParseError {
        kind: cssparser::ParseErrorKind::Custom(()),
        location: cssparser::SourceLocation { line: 0, column: 0 },
    };
    let token = parser.next().map_err(|_| fail())?.clone();

    if let cssparser::Token::Dimension { value, unit, .. } = &token {
        return super::super::calc::length_of(*value, unit).ok_or_else(fail);
    }
    if let cssparser::Token::Function(name) = &token {
        return math_length(name, parser).ok_or(fail());
    }

    if matches!(token, cssparser::Token::Number { value, .. } if value == 0.0) {
        return Ok(crate::contracts::Spacing::points(0.0));
    }
    Err(fail())
}

fn take_important(parser: &mut cssparser::Parser<'_, '_>) -> bool {
    parser
        .try_parse(|input| {
            input.expect_delim('!')?;
            input.expect_ident_matching("important")
        })
        .is_ok()
}

pub(crate) fn parse_font_size(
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
    if let cssparser::Token::Ident(word) = &token {
        return super::super::font_size_keyword::spacing_of(word).ok_or(());
    }

    if let cssparser::Token::Dimension { value, unit, .. } = &token {
        return super::super::calc::length_of(*value, unit).ok_or(());
    }
    if let cssparser::Token::Function(name) = &token {
        return math_length(name, parser).ok_or(());
    }
    Err(())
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
    if spacing.is_negative() {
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
    spacing.is_zero()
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

pub(crate) fn parse_line_height(
    parser: &mut cssparser::Parser<'_, '_>,
) -> Result<DeclaredLineHeight, ()> {
    if parser
        .try_parse(|p| p.expect_ident_matching("normal"))
        .is_ok()
    {
        return Ok(DeclaredLineHeight::Factor(NORMAL_LINE_HEIGHT));
    }
    let factor = |number: f32| {
        (number.is_finite() && (0.0..=MAX_LENGTH_POINTS).contains(&number))
            .then_some(DeclaredLineHeight::Factor(number))
            .ok_or(())
    };
    if let Ok(number) = parser.try_parse(cssparser::Parser::expect_number) {
        return factor(number);
    }
    if let Ok(fraction) = parser.try_parse(cssparser::Parser::expect_percentage) {
        return factor(fraction);
    }
    let length = if let Ok(word) = parser.try_parse(|p| p.expect_function().cloned()) {
        match calc::parse_block(parser, calc::function(&word).ok_or(())?).map_err(|_| ())? {
            Quantity::Number(number) => return factor(number),
            Quantity::Length(SpecifiedLength::Linear(length)) => length,
            Quantity::Length(SpecifiedLength::Pair(..) | SpecifiedLength::Scale(..)) => {
                return Err(());
            }
        }
    } else {
        parser.try_parse(parse_length_value).map_err(|_| ())?
    };

    (!length.is_negative())
        .then_some(DeclaredLineHeight::Length(length))
        .ok_or(())
}

pub(crate) fn parse_font_weight(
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
            "normal" | "lighter" => Ok(FontWeight::Normal),
            "bold" | "bolder" => Ok(FontWeight::Bold),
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

fn radial(parser: &mut cssparser::Parser<'_, '_>) -> Result<crate::contracts::Radial, ()> {
    use crate::contracts::{Radial, RadialShape};
    parser
        .expect_function_matching("radial-gradient")
        .map_err(|_| ())?;
    let image = parser
        .parse_nested_block(|p| {
            let shape = if p.try_parse(|p| p.expect_ident_matching("circle")).is_ok() {
                p.expect_comma()?;
                RadialShape::Circle
            } else {
                if p.try_parse(|p| p.expect_ident_matching("ellipse")).is_ok() {
                    p.expect_comma()?;
                }
                RadialShape::Ellipse
            };
            let stop = |input: &mut cssparser::Parser<'_, '_>| match border::colour(
                input,
                BACKGROUND_NAMING,
            ) {
                border::Colour::Used(border::SpecifiedColour::Explicit(colour)) => Some(colour),
                border::Colour::Used(border::SpecifiedColour::CurrentColor)
                | border::Colour::Refused(_)
                | border::Colour::Malformed => None,
            };
            let start = stop(p).ok_or_else(|| p.new_custom_error(()))?;
            p.expect_comma()?;
            let end = stop(p).ok_or_else(|| p.new_custom_error(()))?;
            Ok(Radial { shape, start, end })
        })
        .map_err(|_: cssparser::ParseError<'_, ()>| ())?;
    if !super::super::colour_function::nothing_but_important_left(parser) {
        return Err(());
    }
    Ok(image)
}

fn background(
    name: &str,
    parser: &mut cssparser::Parser<'_, '_>,
    rules: crate::contracts::BoxWidthRules,
) -> Outcome {
    if rules == crate::contracts::BoxWidthRules::Admitted && name != "background-color" {
        if let Ok(image) = parser.try_parse(radial) {
            return Outcome::Value(Property::RadialImage {
                image,
                shorthand: name == "background",
            });
        }
        let reset = parser
            .try_parse(|p| {
                let word = p.expect_ident().map_err(|_| ())?;
                if !(word.eq_ignore_ascii_case("none")
                    || (name == "background" && word.eq_ignore_ascii_case("transparent")))
                    || !super::super::colour_function::nothing_but_important_left(p)
                {
                    return Err(());
                }
                Ok(())
            })
            .is_ok();
        if name == "background-image" {
            if !reset {
                while parser.next().is_ok() {}
            }
            return Outcome::Value(Property::BackgroundImage(
                (!reset).then(|| "background-image".to_owned()),
            ));
        }
        if name == "background" {
            if reset {
                return Outcome::Value(Property::BackgroundReset);
            }
            let result = background_value(name, parser);
            return if let Outcome::Value(Property::Background(value)) = result {
                Outcome::Value(Property::BackgroundShorthand(value))
            } else {
                result
            };
        }
    }
    background_value(name, parser)
}

fn background_value(name: &str, parser: &mut cssparser::Parser<'_, '_>) -> Outcome {
    if matches!(name, "background" | "background-color")
        && let Ok((colour, alpha)) = super::super::colour_function::translucent(parser)
    {
        return Outcome::Value(Property::Background(if alpha <= 0.0 {
            BackgroundValue::Transparent
        } else {
            BackgroundValue::Translucent { colour, alpha }
        }));
    }
    match name {
        "background" => match parser.try_parse(|p| match border::colour(p, BACKGROUND_NAMING) {
            border::Colour::Used(specified)
                if super::super::colour_function::nothing_but_important_left(p) =>
            {
                Ok(specified)
            }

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
