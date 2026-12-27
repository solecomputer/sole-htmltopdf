use super::contracts::{Row, RowFrame};
use super::declared_height::{declared_content_bottom, row_minimums_for};
use super::fixed;
use super::gather::{
    column_intrinsics, gather_table, pend_marks, place_strays, shade_columns, solve_columns,
    split_columns, used_table_width,
};

use super::rows::natural_row_height;
use super::rows::place_row;
use crate::contracts::BreakInside;
use crate::contracts::{BoxNode, Error};
use crate::layout::blocks::{Collapse, Extent, record_border};
use crate::layout::contracts::{OwnBorder, Sink};

fn mark_top(
    sink: &mut Sink<'_>,
    anchors: &[crate::fragments::AnchorId],
    left: f32,
    top: f32,
) -> Result<(), Error> {
    for anchor in anchors {
        sink.units.mark_next_at(
            *anchor,
            crate::contracts::Length::try_new(left, "a fragment mark's left edge")?,
            crate::contracts::Length::try_new(top, "a fragment mark's top edge")?,
        );
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct RowGrid<'a> {
    left: f32,
    widths: &'a [f32],
    spacing: f32,
    down: f32,

    columns: &'a [crate::contracts::Surface],
    table: crate::contracts::Surface,
}

fn place_table_rows(
    rows: Vec<Row>,
    grid: RowGrid<'_>,
    content: Option<f32>,
    strays: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let minimums = {
        let measure = |row: &Row| {
            natural_row_height(&row.cells, row.surface, grid.widths, grid.spacing, sink)
        };
        row_minimums_for(&rows, measure, grid.down, content, strays, sink)?
    };
    for (row, minimum) in rows.into_iter().zip(minimums) {
        row_break(row.before, sink, cursor, pending);
        mark_top(sink, &row.anchors, grid.left, *cursor)?;

        let asked = row_break_inside(&row.cells);
        let (first, top) = (sink.units.len(), *cursor);
        let surfaces = if row.surface == grid.table {
            grid.columns
        } else {
            &[]
        };
        let frame = RowFrame {
            left: grid.left,
            widths: grid.widths,
            spacing: grid.spacing,
            minimum,
            surfaces,
        };
        place_row(row.cells, row.surface, frame, cursor, sink)?;
        sink.keep(asked, first, Some(top), *cursor);
        row_break(row.after, sink, cursor, pending);
        *cursor += grid.down;
    }
    Ok(())
}

fn record_table_border(
    border: crate::contracts::BorderEdges,
    surface: crate::contracts::Surface,
    paints: bool,
    outline: Option<crate::contracts::BoxOutline>,
    shadows: &[crate::contracts::UsedShadow],
    sink: &mut Sink<'_>,
    extent: Extent,
) -> Result<(), Error> {
    let first_own = sink.decorations.len();
    record_border(border, surface, paints, sink, OwnBorder::Emit, extent, None)?;
    super::super::box_outline::record(outline, sink, OwnBorder::Emit, extent)?;
    super::super::box_shadow::record(shadows, first_own, sink, OwnBorder::Emit, extent)
}

#[allow(
    clippy::too_many_lines,
    reason = "the table's placement is one sequence over one shared cursor (margins, border box, rows, bottom, own border); splitting it threads the cursor and sink through each step, hiding the order the sequence depends on. The declared-height steps are in helpers."
)]
pub(crate) fn place_table(
    node: BoxNode,
    outer_left: f32,
    outer_width: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let BoxNode {
        children,
        margin,
        mut padding,
        mut border,
        width,
        font_size,
        table,
        page_breaks,
        anchor,
        surface: table_surface,
        declared_table_height,
        ..
    } = node;

    let (columns, children) = split_columns(children);
    let (mut rows, strays, table_marks, trailing_marks) =
        gather_table(children, sink.ignored_borders, anchor);
    shade_columns(&mut rows, &columns, table_surface);
    let rowless = rows.is_empty();

    let (across, down) =
        crate::layout::collapse::apply(table, font_size, &mut rows, &mut border, &mut padding)?;

    let first_unit = sink.units.len();
    pending.absorb(margin.top.get());
    let border_box_top = if border.top.used_width() > 0.0 || padding.top.get() > 0.0 {
        pending.flush_into(cursor);
        let top = *cursor;
        *cursor += border.top.used_width() + padding.top.get();
        Some(top)
    } else {
        None
    };

    pending.flush_into(cursor);
    let content_top = *cursor;
    let table_top = border_box_top.unwrap_or(*cursor);

    let vertical_inset = border.top.used_width()
        + padding.top.get()
        + border.bottom.used_width()
        + padding.bottom.get();
    let content_bottom = declared_content_bottom(
        declared_table_height,
        node.box_sizing,
        content_top,
        vertical_inset,
    );
    let content_height = content_bottom.map(|bottom| bottom - content_top);

    let left_inset = border.left.used_width() + padding.left.get();
    let right_inset = border.right.used_width() + padding.right.get();
    let filled = outer_width - margin.left.get() - margin.right.get() - left_inset - right_inset;
    let declared_content = |declared: f32| match node.box_sizing {
        crate::contracts::BoxSizing::ContentBox => declared,
        crate::contracts::BoxSizing::BorderBox => (declared - left_inset - right_inset).max(0.0),
    };
    let available = match width {
        crate::contracts::Width::Auto => filled,
        crate::contracts::Width::Fixed(spacing) => {
            declared_content(spacing.resolve(font_size)?.get())
        }
        crate::contracts::Width::Percent(fraction) => declared_content(outer_width * fraction),
    };

    let mut solved = available;
    let mut column_widths: Vec<f32> = Vec::new();
    if !rows.is_empty() {
        let (used, widths) = if table.layout == crate::contracts::TableLayout::Fixed
            && !matches!(width, crate::contracts::Width::Auto)
        {
            let requests = fixed::requests_of(&rows)?;
            let solved_fixed =
                fixed::solve(fixed::grid_columns(&rows), &requests, available, across);
            fixed::release_cell_widths(&mut rows);
            (solved_fixed.used, solved_fixed.widths)
        } else {
            let intrinsics = column_intrinsics(&rows, across)?;
            let used = used_table_width(
                available,
                &intrinsics,
                matches!(width, crate::contracts::Width::Auto),
                across,
            );
            (used, solve_columns(&intrinsics, used, across))
        };
        solved = used;
        column_widths = widths;
    }

    let left_margin = crate::layout::widths::resolved_left_margin(
        outer_width,
        solved,
        left_inset + right_inset,
        crate::layout::widths::FixedSides {
            left: margin.left.get(),
            right: margin.right.get(),
        },
        node.auto_margins,
    );
    let left = outer_left + left_margin + left_inset;

    let own: &[crate::fragments::AnchorId] = if rowless { &table_marks } else { &[] };
    pend_marks(sink, own.iter(), left)?;

    let (below, strays): (Vec<BoxNode>, Vec<BoxNode>) = strays
        .into_iter()
        .partition(|stray| stray.caption_side == Some(crate::contracts::CaptionSide::Bottom));
    let strays_top = *cursor;

    place_strays(strays, left, solved, cursor, pending, sink)?;
    let strays_height = *cursor - strays_top;

    if !rows.is_empty() {
        *cursor += down;
        mark_top(sink, &table_marks, left, table_top)?;
        let grid = RowGrid {
            left,
            widths: &column_widths,
            spacing: across,
            down,
            columns: &columns,
            table: table_surface,
        };
        place_table_rows(
            rows,
            grid,
            content_height,
            strays_height,
            cursor,
            pending,
            sink,
        )?;
    }

    if let Some(bottom) = content_bottom
        && *cursor < bottom
    {
        *cursor = bottom;
    }

    if border.bottom.used_width() > 0.0 || padding.bottom.get() > 0.0 {
        pending.flush_into(cursor);
        *cursor += border.bottom.used_width() + padding.bottom.get();
    }
    sink.keep(page_breaks.inside, first_unit, border_box_top, *cursor);

    record_table_border(
        border,
        node.surface,
        node.paints,
        node.outline,
        &node.shadows,
        sink,
        Extent {
            first_unit,

            first_record: sink.decorations.len(),

            top: Some(table_top),
            empty_top: table_top,
            ink: node.marks.paints(),
            bottom: *cursor,
            left: left - left_inset,
            width: solved + left_inset + right_inset,
        },
    )?;

    place_strays(below, left, solved, cursor, pending, sink)?;

    pend_marks(sink, trailing_marks.iter(), left)?;

    pending.absorb(margin.bottom.get());
    Ok(())
}

fn row_break_inside(cells: &[BoxNode]) -> BreakInside {
    cells
        .iter()
        .map(|cell| cell.page_breaks.inside)
        .find(|inside| *inside == BreakInside::Avoid)
        .unwrap_or_default()
}

fn row_break(
    kind: crate::contracts::PageBreak,
    sink: &mut Sink<'_>,
    cursor: &mut f32,
    pending: &mut Collapse,
) {
    sink.request_break(kind, cursor, pending);
    if let (crate::contracts::PageBreak::Avoid, Some(breaks)) = (kind, sink.breaks.as_deref_mut()) {
        breaks.applied = breaks.applied.saturating_add(1);
    }
}
