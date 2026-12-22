use super::tables::{GridSpan, Row, grid_spans, grid_width};
use crate::contracts::{BorderEdges, BorderModel, BorderSide, Edges, Error, FontSize, TableStyle};

fn wider(first: BorderSide, second: BorderSide) -> BorderSide {
    if second.used_width() > first.used_width() {
        second
    } else {
        first
    }
}

pub(super) fn apply(
    table: TableStyle,
    font_size: FontSize,
    rows: &mut [Row],
    border: &mut BorderEdges,
    padding: &mut Edges,
) -> Result<(f32, f32), Error> {
    Ok(match table.borders {
        BorderModel::Separate => (
            table.spacing_across.resolve(font_size)?.get(),
            table.spacing_down.resolve(font_size)?.get(),
        ),
        BorderModel::Collapse => {
            resolve(rows, border);
            *padding = Edges::zero();
            (0.0, 0.0)
        }
    })
}

fn resolve(rows: &mut [Row], table: &mut BorderEdges) {
    share_inner(rows);
    share_outer(rows, table);
}

fn share_inner(rows: &mut [Row]) {
    for Row { cells, .. } in rows.iter_mut() {
        let mut earlier = BorderSide::None;
        for (index, cell) in cells.iter_mut().enumerate() {
            if index > 0 {
                cell.border.left = wider(earlier, cell.border.left);
            }
            earlier = cell.border.right;
        }

        let count = cells.len();
        for cell in cells.iter_mut().take(count.saturating_sub(1)) {
            cell.border.right = BorderSide::None;
        }
    }
    let mut remaining = rows;
    while let Some((upper, below)) = remaining.split_first_mut() {
        if let Some(lower) = below.first_mut() {
            share_between(upper, lower);
        }
        remaining = below;
    }
}

fn share_between(upper: &mut Row, lower: &mut Row) {
    let pairs = overlapping(&grid_spans(&upper.cells), &grid_spans(&lower.cells));
    for &(above, below) in &pairs {
        if let (Some(side), Some(cell)) = (
            upper.cells.get(above).map(|cell| cell.border.bottom),
            lower.cells.get_mut(below),
        ) {
            cell.border.top = wider(side, cell.border.top);
        }
    }
    for &(above, _) in &pairs {
        if let Some(cell) = upper.cells.get_mut(above) {
            cell.border.bottom = BorderSide::None;
        }
    }
}

fn overlapping(upper: &[GridSpan], lower: &[GridSpan]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let (mut above, mut below) = (0_usize, 0_usize);
    while let (Some(up), Some(down)) = (upper.get(above), lower.get(below)) {
        if up.start() < down.end() && down.start() < up.end() {
            pairs.push((above, below));
        }
        if up.end() <= down.end() {
            above += 1;
        } else {
            below += 1;
        }
    }
    pairs
}

fn share_outer(rows: &mut [Row], table: &mut BorderEdges) {
    let columns = rows
        .iter()
        .map(|Row { cells, .. }| grid_width(cells))
        .max()
        .unwrap_or(0);
    if columns == 0 {
        return;
    }
    if rows.iter().all(|Row { cells, .. }| !cells.is_empty()) {
        for cell in rows
            .iter_mut()
            .filter_map(|Row { cells, .. }| cells.first_mut())
        {
            cell.border.left = wider(cell.border.left, table.left);
        }
        table.left = BorderSide::None;
    }
    if rows
        .iter()
        .all(|Row { cells, .. }| grid_width(cells) == columns)
    {
        for cell in rows
            .iter_mut()
            .filter_map(|Row { cells, .. }| cells.last_mut())
        {
            cell.border.right = wider(cell.border.right, table.right);
        }
        table.right = BorderSide::None;
    }
    if let Some(Row { cells, .. }) = rows
        .first_mut()
        .filter(|row| grid_width(&row.cells) == columns)
    {
        for cell in cells {
            cell.border.top = wider(cell.border.top, table.top);
        }
        table.top = BorderSide::None;
    }
    if let Some(Row { cells, .. }) = rows
        .last_mut()
        .filter(|row| grid_width(&row.cells) == columns)
    {
        for cell in cells {
            cell.border.bottom = wider(cell.border.bottom, table.bottom);
        }
        table.bottom = BorderSide::None;
    }
}
