use crate::contracts::{CellAlign, Display, VerticalAlign};

pub(super) fn align(
    declared: Option<VerticalAlign>,
    inherited: CellAlign,
    display: Display,
) -> (CellAlign, Option<&'static str>) {
    let in_table = match display {
        Display::RowGroup
        | Display::Row
        | Display::Cell
        | Display::ColumnGroup
        | Display::Column => true,

        Display::Table => return (CellAlign::default(), None),
        Display::Block
        | Display::Inline
        | Display::Flex
        | Display::InlineFlex
        | Display::InlineBlock => false,
    };
    let Some(declared) = declared else {
        return (inherited, None);
    };
    match (declared, in_table) {
        (VerticalAlign::Top, true) => (CellAlign::Top, None),
        (VerticalAlign::Middle, true) => (CellAlign::Middle, None),
        (VerticalAlign::Bottom, true) => (CellAlign::Bottom, None),

        (VerticalAlign::Baseline, true) => (CellAlign::Baseline, None),
        (
            VerticalAlign::Sub
            | VerticalAlign::Super
            | VerticalAlign::Raise(_)
            | VerticalAlign::RaisePercent(_),
            true,
        ) => (inherited, Some("vertical-align: a shift on a table cell")),
        (VerticalAlign::Top, false) => {
            (inherited, Some("vertical-align: top outside a table cell"))
        }

        (
            VerticalAlign::Middle | VerticalAlign::Raise(_) | VerticalAlign::RaisePercent(_),
            false,
        ) if matches!(display, Display::InlineBlock | Display::InlineFlex) => (
            inherited,
            Some("vertical-align on an inline-block or inline flex box"),
        ),

        (VerticalAlign::Middle, false) if display == Display::Inline => (inherited, None),
        (VerticalAlign::Middle, false) => (
            inherited,
            Some("vertical-align: middle outside a table cell"),
        ),
        (VerticalAlign::Bottom, false) => (
            inherited,
            Some("vertical-align: bottom outside a table cell"),
        ),
        (
            VerticalAlign::Baseline
            | VerticalAlign::Sub
            | VerticalAlign::Super
            | VerticalAlign::Raise(_)
            | VerticalAlign::RaisePercent(_),
            false,
        ) => (inherited, None),
    }
}
