use super::contracts::Row;
use super::grid::{GridSpan, grid_spans, grid_width, inner_spacing};
use crate::contracts::BreakInside;
use crate::contracts::{BoxNode, Display, Error};
use crate::layout::blocks::{Collapse, place};
use crate::layout::contracts::{OwnBorder, Sink};
use crate::layout::intrinsic_width::Intrinsic;

pub(crate) fn split_columns(
    children: Vec<BoxNode>,
) -> (Vec<crate::contracts::Surface>, Vec<BoxNode>) {
    let mut columns: Vec<crate::contracts::Surface> = Vec::new();
    let mut rest: Vec<BoxNode> = Vec::new();
    for child in children {
        if child.display == Display::Column {
            columns.push(child.surface);
        } else {
            rest.push(child);
        }
    }
    (columns, rest)
}

pub(crate) fn shade_columns(
    rows: &mut [Row],
    columns: &[crate::contracts::Surface],
    table: crate::contracts::Surface,
) {
    for row in rows {
        let row_surface = row.surface;
        if row_surface != table {
            continue;
        }
        let spans = grid_spans(&row.cells);
        for (cell, place) in row.cells.iter_mut().zip(spans) {
            if cell.surface != row_surface || cell.surface_declared || place.columns() != 1 {
                continue;
            }
            let Some(column) = columns.get(place.start()) else {
                continue;
            };
            cell.surface = *column;
        }
    }
}

pub(crate) fn gather_table(
    children: Vec<BoxNode>,
    ignored_borders: &mut usize,
    anchor: Option<crate::fragments::AnchorId>,
) -> (
    Vec<Row>,
    Vec<BoxNode>,
    Vec<crate::fragments::AnchorId>,
    Vec<crate::fragments::AnchorId>,
) {
    let mut rows: Vec<Row> = Vec::new();
    let mut strays: Vec<BoxNode> = Vec::new();
    let mut trailing_marks: Vec<crate::fragments::AnchorId> = Vec::new();
    collect_rows(
        children,
        &mut rows,
        &mut strays,
        ignored_borders,
        &mut trailing_marks,
    );
    let table_marks: Vec<crate::fragments::AnchorId> = anchor.into_iter().collect();
    (rows, strays, table_marks, trailing_marks)
}

pub(crate) fn pend_marks<'a>(
    sink: &mut Sink<'_>,
    anchors: impl Iterator<Item = &'a crate::fragments::AnchorId>,
    left: f32,
) -> Result<(), Error> {
    for anchor in anchors {
        sink.units.mark_next(
            *anchor,
            crate::contracts::Length::try_new(left, "a fragment mark's left edge")?,
        );
    }
    Ok(())
}

pub(crate) fn place_strays(
    strays: Vec<BoxNode>,
    left: f32,
    available: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    for stray in strays {
        place(
            stray,
            crate::contracts::UsableWidth::span(left, available)?,
            cursor,
            pending,
            sink,
            OwnBorder::Emit,
        )?;
    }
    Ok(())
}

pub(crate) fn column_intrinsics(rows: &[Row], spacing: f32) -> Result<Vec<Intrinsic>, Error> {
    let columns = rows
        .iter()
        .map(|row| grid_width(&row.cells))
        .max()
        .unwrap_or(0);
    let mut intrinsics = vec![Intrinsic { min: 0.0, max: 0.0 }; columns];
    let mut spanning: Vec<(GridSpan, Intrinsic)> = Vec::new();
    for Row { cells, .. } in rows {
        for (cell, place) in cells.iter().zip(grid_spans(cells)) {
            let cell_width = Intrinsic::of(cell);
            if place.columns() != 1 {
                spanning.push((place, cell_width));
                continue;
            }
            let column = intrinsics
                .get_mut(place.start())
                .ok_or(Error::InvariantBroken {
                    context: "a cell starts past the grid",
                })?;
            column.min = column.min.max(cell_width.min);
            column.max = column.max.max(cell_width.max);
        }
    }

    spanning.sort_by_key(|(place, _)| place.columns());
    for (place, need) in spanning {
        let covered =
            intrinsics
                .get_mut(place.start()..place.end())
                .ok_or(Error::InvariantBroken {
                    context: "a spanning cell covers columns the grid does not hold",
                })?;
        let gaps = inner_spacing(place.columns(), spacing);
        widen_minimum(covered, need.min - gaps)?;
        widen_maximum(covered, need.max - gaps)?;
    }
    Ok(intrinsics)
}

fn widen_minimum(covered: &mut [Intrinsic], need: f32) -> Result<(), Error> {
    let excess = need - covered.iter().map(|column| column.min).sum::<f32>();
    if excess <= 0.0 {
        return Ok(());
    }
    let shares = shares_by_maxima(covered)?;
    for (column, share) in covered.iter_mut().zip(shares) {
        column.min += excess * share;
        column.max = column.max.max(column.min);
    }
    Ok(())
}

fn widen_maximum(covered: &mut [Intrinsic], need: f32) -> Result<(), Error> {
    let excess = need - covered.iter().map(|column| column.max).sum::<f32>();
    if excess <= 0.0 {
        return Ok(());
    }
    let shares = shares_by_maxima(covered)?;
    for (column, share) in covered.iter_mut().zip(shares) {
        column.max += excess * share;
    }
    Ok(())
}

fn shares_by_maxima(covered: &[Intrinsic]) -> Result<Vec<f32>, Error> {
    if covered.is_empty() {
        return Ok(Vec::new());
    }
    let total: f32 = covered.iter().map(|column| column.max.max(0.0)).sum();
    if total > 0.0 {
        return Ok(covered
            .iter()
            .map(|column| column.max.max(0.0) / total)
            .collect());
    }

    let count = u16::try_from(covered.len()).map_err(|_| Error::InvariantBroken {
        context: "a span covers more columns than the bound allows",
    })?;
    Ok(vec![1.0 / f32::from(count); covered.len()])
}

pub(crate) fn collect_rows(
    children: Vec<BoxNode>,
    out: &mut Vec<Row>,
    strays: &mut Vec<BoxNode>,
    ignored_borders: &mut usize,
    group_marks: &mut Vec<crate::fragments::AnchorId>,
) {
    for child in children {
        if matches!(child.display, Display::Row | Display::RowGroup) && child.border.any() {
            *ignored_borders = ignored_borders.saturating_add(1);
        }
        match child.display {
            Display::Column | Display::ColumnGroup => {}
            Display::Row => {
                let (surface, inside, anchor) =
                    (child.surface, child.page_breaks.inside, child.anchor);
                let (before, after) = (child.page_breaks.before, child.page_breaks.after);
                let mut cells = cells_of(child);

                if inside == BreakInside::Avoid {
                    for cell in &mut cells {
                        cell.page_breaks.inside = inside;
                    }
                }
                let mut anchors: Vec<crate::fragments::AnchorId> = anchor.into_iter().collect();
                anchors.append(group_marks);
                out.push(Row {
                    surface,
                    anchors,
                    cells,
                    before,
                    after,
                });
            }
            Display::RowGroup => {
                group_marks.extend(child.anchor);
                collect_rows(child.children, out, strays, ignored_borders, group_marks);
            }

            Display::Block
            | Display::Inline
            | Display::Flex
            | Display::InlineFlex
            | Display::InlineBlock
            | Display::Table
            | Display::Cell => {
                strays.push(child);
            }
        }
    }
}

pub(crate) fn cells_of(row: BoxNode) -> Vec<BoxNode> {
    let mut cells: Vec<BoxNode> = Vec::new();
    let mut pending_anonymous: Vec<BoxNode> = Vec::new();
    for child in row.children {
        if child.display == Display::Cell {
            flush_anonymous(&mut pending_anonymous, &mut cells);
            cells.push(child);
            continue;
        }
        let blank = child.children.is_empty() && {
            #[allow(
                clippy::match_same_arms,
                reason = "a break and an image are not blank for different reasons; \
                              merging them couples two unrelated rules"
            )]
            match &child.content {
                crate::contracts::InlineContent::Text(text) => text.trim().is_empty(),

                crate::contracts::InlineContent::ForcedBreak => false,

                crate::contracts::InlineContent::Replaced(_)
                | crate::contracts::InlineContent::Placed(_)
                | crate::contracts::InlineContent::Vector(_) => false,
                crate::contracts::InlineContent::Empty => true,
            }
        };
        if blank {
            continue;
        }
        pending_anonymous.push(child);
    }
    flush_anonymous(&mut pending_anonymous, &mut cells);
    cells
}

fn flush_anonymous(run: &mut Vec<BoxNode>, cells: &mut Vec<BoxNode>) {
    if run.is_empty() {
        return;
    }
    let children = std::mem::take(run);
    let Some(first) = children.first() else {
        return;
    };
    cells.push(BoxNode {
        auto_margins: crate::contracts::AutoMargins::default(),
        anchor: None,
        box_sizing: crate::contracts::BoxSizing::ContentBox,
        declared_cell_height: None,
        column_span: crate::contracts::ColumnSpan::ONE,
        declared_table_height: None,
        caption_side: None,
        page_breaks: crate::contracts::PageBreaks::default(),
        marker: None,
        flex_container: crate::contracts::BoxFlexContainer::default(),
        flex_item: crate::contracts::BoxFlexItem::default(),
        link: None,
        content: crate::contracts::InlineContent::Empty,

        border: crate::contracts::BorderEdges::default(),
        font_size: first.font_size,
        margin: crate::contracts::Edges::zero(),
        padding: crate::contracts::Edges::zero(),
        min_height: 0.0,
        picture_style: crate::contracts::PictureStyle::default(),
        line_height: first.line_height,
        text_indent: first.text_indent,

        column_count: None,
        column_width: None,
        column_gap: first.column_gap,
        column_rule: None,
        outline: None,
        shadows: Vec::new(),
        authored_face: first.authored_face.clone(),

        colour: first.colour,

        marks: crate::contracts::TextMarks::default(),
        white_space: crate::contracts::WhiteSpace::Normal,
        tab_size: crate::contracts::TabSize::INITIAL,
        word_wrap: crate::contracts::WordWrap::Normal,
        max_width: crate::contracts::Width::Auto,
        min_width: crate::contracts::Width::Auto,
        border_radius: crate::contracts::RadiusSpec::SQUARE,
        table: first.table,
        surface: first.surface,
        surface_declared: false,
        paints: first.paints,
        width: crate::contracts::Width::Auto,
        display: Display::Cell,
        text_align: first.text_align,
        text_align_last: first.text_align_last,
        face: first.face,
        children,
    });
}

pub(crate) fn used_table_width(
    declared: f32,
    intrinsics: &[Intrinsic],
    is_auto: bool,
    spacing: f32,
) -> f32 {
    let gaps = spacing_total(intrinsics.len(), spacing);
    let total_min: f32 = intrinsics.iter().map(|column| column.min).sum::<f32>() + gaps;
    let total_max: f32 = intrinsics.iter().map(|column| column.max).sum::<f32>() + gaps;
    if is_auto {
        total_max.min(declared).max(total_min)
    } else {
        declared.max(total_min)
    }
}

fn spacing_total(columns: usize, spacing: f32) -> f32 {
    u16::try_from(columns.saturating_add(1)).map_or(0.0, |gaps| f32::from(gaps) * spacing)
}

pub(crate) fn solve_columns(intrinsics: &[Intrinsic], used: f32, spacing: f32) -> Vec<f32> {
    let used = used - spacing_total(intrinsics.len(), spacing);
    let total_min: f32 = intrinsics.iter().map(|column| column.min).sum();
    let total_want: f32 = intrinsics
        .iter()
        .map(|column| (column.max - column.min).max(0.0))
        .sum();
    let slack = (used - total_min).max(0.0);

    let shared = slack.min(total_want);
    let mut widths: Vec<f32> = intrinsics
        .iter()
        .map(|column| {
            let want = (column.max - column.min).max(0.0);
            if total_want <= 0.0 {
                column.min
            } else {
                column.min + shared * (want / total_want)
            }
        })
        .collect();

    let residue = slack - shared;
    if residue > 0.0 {
        let total_max: f32 = intrinsics.iter().map(|column| column.max.max(0.0)).sum();
        for (width, column) in widths.iter_mut().zip(intrinsics) {
            if total_max > 0.0 {
                *width += residue * (column.max.max(0.0) / total_max);
            } else if let Some(count) = u16::try_from(intrinsics.len())
                .ok()
                .filter(|count| *count > 0)
            {
                *width += residue / f32::from(count);
            }
        }
    }
    widths
}
