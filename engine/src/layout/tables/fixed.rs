use super::contracts::Row;
use super::grid::{grid_spans, grid_width, inner_spacing};
use crate::contracts::{BoxNode, BoxSizing, Error, Width};

const MOST_LENGTH: f32 = 1.0e7;

const MOST_SHARE: f32 = 1.0e4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Ask {
    Length(f32),

    Share(f32),
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Request {
    pub(super) start: usize,
    pub(super) columns: usize,
    pub(super) ask: Ask,
    pub(super) floor: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Fixed {
    pub(super) widths: Vec<f32>,
    pub(super) used: f32,
}

pub(super) fn grid_columns(rows: &[Row]) -> usize {
    rows.iter()
        .map(|row| grid_width(&row.cells))
        .max()
        .unwrap_or(0)
}

pub(super) fn requests_of(rows: &[Row]) -> Result<Vec<Request>, Error> {
    let Some(first) = rows.first() else {
        return Ok(Vec::new());
    };
    first
        .cells
        .iter()
        .zip(grid_spans(&first.cells))
        .map(|(cell, place)| {
            Ok(Request {
                start: place.start(),
                columns: place.columns(),
                ask: ask_of(cell)?,
                floor: insets_of(cell),
            })
        })
        .collect()
}

fn insets_of(cell: &BoxNode) -> f32 {
    cell.padding.left.get() + cell.padding.right.get() + cell.border.horizontal()
}

fn ask_of(cell: &BoxNode) -> Result<Ask, Error> {
    Ok(match cell.width {
        Width::Percent(share) if share.is_finite() && share >= 0.0 => Ask::Share(share),

        Width::Auto | Width::Percent(_) => Ask::Auto,
        Width::Fixed(spacing) => {
            let declared = spacing.resolve(cell.font_size)?;
            let outer = match cell.box_sizing {
                BoxSizing::ContentBox => declared.get() + insets_of(cell),
                BoxSizing::BorderBox => declared.get(),
            };
            Ask::Length(outer.max(insets_of(cell)))
        }
    })
}

pub(super) fn release_cell_widths(rows: &mut [Row]) {
    for row in rows {
        for cell in &mut row.cells {
            cell.width = Width::Auto;
        }
    }
}

pub(super) fn solve(columns: usize, requests: &[Request], available: f32, spacing: f32) -> Fixed {
    let gaps = u16::try_from(columns.saturating_add(1)).map_or(0.0, |n| f32::from(n) * spacing);
    let budget = (available - gaps).max(0.0);
    let mut widths: Vec<Option<f32>> = vec![None; columns];
    let covered = |request: &Request| request.start..request.start.saturating_add(request.columns);
    let count = |request: &Request| u16::try_from(request.columns.max(1)).map_or(1.0, f32::from);

    for request in requests {
        if let Ask::Length(outer) = request.ask {
            let each = (outer.min(MOST_LENGTH) - inner_spacing(request.columns, spacing)).max(0.0)
                / count(request);
            for slot in widths.get_mut(covered(request)).into_iter().flatten() {
                *slot = Some(each);
            }
        }
    }
    let lengths: f32 = widths.iter().flatten().sum();
    let wanted: f32 = requests
        .iter()
        .filter_map(|request| match request.ask {
            Ask::Share(share) => Some(share.min(MOST_SHARE) * budget),
            Ask::Length(_) | Ask::Auto => None,
        })
        .sum();
    let scale = if wanted > 0.0 {
        ((budget - lengths).max(0.0) / wanted).min(1.0)
    } else {
        1.0
    };
    for request in requests {
        if let Ask::Share(share) = request.ask {
            let each = share.min(MOST_SHARE) * budget * scale / count(request);
            for slot in widths.get_mut(covered(request)).into_iter().flatten() {
                *slot = Some(each);
            }
        }
    }
    let set: f32 = widths.iter().flatten().sum();
    let unset = widths.iter().filter(|slot| slot.is_none()).count();
    let mut columns_out: Vec<f32> = match u16::try_from(unset).ok().filter(|n| *n > 0) {
        Some(n) => {
            let each = (budget - set).max(0.0) / f32::from(n);
            widths.iter().map(|slot| slot.unwrap_or(each)).collect()
        }
        None => widths.iter().map(|slot| slot.unwrap_or(0.0)).collect(),
    };

    for request in requests {
        let have: f32 = columns_out
            .get(covered(request))
            .map_or(0.0, |span| span.iter().sum())
            + inner_spacing(request.columns, spacing);
        let short = request.floor - have;
        if short > 0.0 {
            let each = short / count(request);
            for width in columns_out.get_mut(covered(request)).into_iter().flatten() {
                *width += each;
            }
        }
    }
    let total: f32 = columns_out.iter().sum::<f32>() + gaps;
    let spare = available - total;
    if spare > 0.0 && unset == 0 {
        let sum: f32 = columns_out.iter().sum();
        let n = u16::try_from(columns_out.len())
            .map_or(1.0, f32::from)
            .max(1.0);
        for width in &mut columns_out {
            *width += if sum > 0.0 {
                spare * *width / sum
            } else {
                spare / n
            };
        }
    }
    let used = columns_out.iter().sum::<f32>() + gaps;
    Fixed {
        widths: columns_out,
        used,
    }
}
