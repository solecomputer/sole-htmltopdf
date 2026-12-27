use super::blocks::{Collapse, place_children};
use super::contracts::Sink;
use super::inline::{BoxStyle, emit_pieces};
use std::ops::Range;

use crate::contracts::{
    Band, BorderSide, BoxNode, CellFlow, CellShade, ColumnRule, Display, Error, FlowUnit,
    FlowUnits, InlineContent, Length, MAX_COLUMN_COUNT, RowOutcome, UnitKind, UsableHeight,
    WhiteSpace,
};

const MAX_ATOMS: usize = 200;

const HEIGHT_TOLERANCE: f32 = 1e-3;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Balance {
    pub(crate) height: f32,

    pub(crate) columns: Vec<usize>,

    pub(crate) exact: bool,
}

fn pack(heights: &[f32], count: usize, limit: f32) -> Option<Vec<usize>> {
    let mut columns = Vec::with_capacity(heights.len());
    let mut column = 0_usize;
    let mut used = 0.0_f32;
    for &height in heights {
        if used > 0.0 && used + height > limit + HEIGHT_TOLERANCE {
            column = column.saturating_add(1);
            used = 0.0;
        }
        if column >= count {
            return None;
        }
        columns.push(column);
        used += height;
    }
    Some(columns)
}

pub(crate) fn balance(heights: &[f32], count: usize) -> Balance {
    let total: f32 = heights.iter().sum();
    let tallest = heights.iter().copied().fold(0.0_f32, f32::max);
    let lower = tallest.max(total / count_as_f32(count));
    if heights.len() > MAX_ATOMS {
        return top_down(heights, count, total);
    }
    let mut candidates: Vec<f32> = Vec::with_capacity(heights.len() * heights.len());
    for start in 0..heights.len() {
        let mut run = 0.0_f32;
        for height in heights.iter().skip(start) {
            run += height;
            candidates.push(run);
        }
    }
    candidates.sort_by(f32::total_cmp);
    candidates.dedup_by(|a, b| (*a - *b).abs() <= HEIGHT_TOLERANCE);
    for candidate in candidates {
        if candidate + HEIGHT_TOLERANCE < lower {
            continue;
        }
        if let Some(columns) = pack(heights, count, candidate) {
            return Balance {
                height: candidate,
                columns,
                exact: true,
            };
        }
    }

    top_down(heights, count, total)
}

fn top_down(heights: &[f32], count: usize, total: f32) -> Balance {
    let height = total / count_as_f32(count);
    let mut columns = Vec::with_capacity(heights.len());
    let mut column = 0_usize;
    let mut used = 0.0_f32;
    for &atom in heights {
        if used > 0.0 && used + atom > height + HEIGHT_TOLERANCE && column + 1 < count {
            column += 1;
            used = 0.0;
        }
        columns.push(column);
        used += atom;
    }
    Balance {
        height,
        columns,
        exact: false,
    }
}

fn count_as_f32(count: usize) -> f32 {
    u16::try_from(count).map_or(f32::MAX, f32::from)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UsedColumns {
    pub(crate) count: u32,

    pub(crate) clamped: bool,
}

pub(crate) fn used_columns(
    declared: Option<u32>,
    width: Option<f32>,
    gap: f32,
    available: f32,
) -> UsedColumns {
    let Some(width) = width else {
        return UsedColumns {
            count: declared.unwrap_or(1),
            clamped: false,
        };
    };
    let denominator = width + gap;
    let fitting = if denominator > 0.0 {
        (available + gap) / denominator
    } else {
        f32::MAX
    };
    let derived = (1..=MAX_COLUMN_COUNT)
        .take_while(|count| column_count_as_f32(*count) <= fitting)
        .last()
        .unwrap_or(1);
    let clamped = column_count_as_f32(MAX_COLUMN_COUNT.saturating_add(1)) <= fitting;
    UsedColumns {
        count: declared.map_or(derived, |declared| declared.min(derived)),
        clamped: clamped && declared.is_none(),
    }
}

fn column_count_as_f32(count: u32) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

fn atoms(children: Vec<BoxNode>, white_space: WhiteSpace) -> Vec<Vec<BoxNode>> {
    let collapses = !white_space.keeps_spaces() && !white_space.keeps_newlines();
    let mut atoms: Vec<Vec<BoxNode>> = Vec::new();
    let mut in_inline_run = false;
    for child in children {
        let inline = is_inline(&child);
        match atoms.last_mut() {
            Some(run) if inline && in_inline_run => run.push(child),
            _ => {
                atoms.push(vec![child]);
                in_inline_run = inline;
            }
        }
    }
    atoms.retain(|atom| !(collapses && atom.iter().all(is_blank_text)));
    atoms
}

fn is_inline(child: &BoxNode) -> bool {
    child.content == InlineContent::ForcedBreak
        || matches!(
            child.display,
            Display::Inline | Display::InlineFlex | Display::InlineBlock
        )
}

fn is_blank_text(child: &BoxNode) -> bool {
    matches!(&child.content, InlineContent::Text(text) if text.trim().is_empty())
        && child.children.is_empty()
}

fn lay_atom(
    atom: Vec<BoxNode>,
    style: &BoxStyle,
    left: f32,
    width: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let mut inline = Vec::new();

    let mut indent = 0.0_f32;
    place_children(
        atom,
        &mut inline,
        style,
        &mut indent,
        left,
        width,
        cursor,
        pending,
        sink,
    )?;
    emit_pieces(
        &mut inline,
        style,
        &mut indent,
        left,
        width,
        cursor,
        pending,
        sink,
    )
}

struct Group {
    units: Range<usize>,

    plain: bool,

    atom_end: f32,
}

#[derive(Debug)]
struct Piece {
    units: Range<usize>,

    weight: f32,
}

struct Canonical {
    units: Vec<Option<FlowUnit>>,

    pieces: Vec<Piece>,
}

fn bottom(unit: &FlowUnit) -> f32 {
    unit.top().get() + unit.height().get()
}

fn step(previous: &mut f32, end: f32) -> f32 {
    let weight = (end - *previous).max(0.0);
    *previous = previous.max(end);
    weight
}

fn plain(node: &BoxNode) -> bool {
    let bordered = [
        &node.border.top,
        &node.border.right,
        &node.border.bottom,
        &node.border.left,
    ]
    .iter()
    .any(|side| !matches!(side, BorderSide::None));
    let padded = [
        node.padding.top,
        node.padding.right,
        node.padding.bottom,
        node.padding.left,
    ]
    .iter()
    .any(|edge| edge.get() > 0.0);
    !bordered && !padded && node.children.iter().all(plain)
}

fn pieces_of(groups: &[Group], units: &[FlowUnit]) -> Vec<Piece> {
    let mut pieces = Vec::with_capacity(units.len());
    let mut previous = 0.0_f32;
    for group in groups {
        let atom_units = units.get(group.units.clone()).unwrap_or(&[]);
        let lines = group.plain
            && !atom_units.is_empty()
            && atom_units
                .iter()
                .all(|unit| matches!(unit.kind(), UnitKind::Line));
        if lines {
            for (offset, unit) in atom_units.iter().enumerate() {
                let index = group.units.start.saturating_add(offset);
                let weight = step(&mut previous, bottom(unit));
                pieces.push(Piece {
                    units: index..index.saturating_add(1),
                    weight,
                });
            }
        } else {
            let last = atom_units.last().map_or(0.0, bottom);
            let weight = step(&mut previous, group.atom_end.max(last));
            pieces.push(Piece {
                units: group.units.clone(),
                weight,
            });
        }
    }
    pieces
}

fn lay_canonical(
    atoms: Vec<Vec<BoxNode>>,
    style: &BoxStyle,
    left: f32,
    width: f32,
    sink: &mut Sink<'_>,
) -> Result<Canonical, Error> {
    let mut units = FlowUnits::new();
    let mut decorations = Vec::new();
    let mut groups = Vec::with_capacity(atoms.len());
    let mut cursor = 0.0_f32;
    let mut pending = Collapse::default();
    {
        let mut local = Sink {
            units: &mut units,
            usable: sink.usable,
            sheet: sink.sheet,
            measuring: sink.measuring,
            escaped: sink.escaped,
            overrun: sink.overrun,
            refitted: sink.refitted,
            limited: sink.limited,
            breaks: None,
            decorations: &mut decorations,
            ignored_borders: sink.ignored_borders,
            flattened: sink.flattened,
            unmeasured_baselines: sink.unmeasured_baselines,
            not_enclosing: sink.not_enclosing,
            trimmed_leading: sink.trimmed_leading,
            columns: sink.columns,
        };
        for atom in atoms {
            let plain = atom.iter().all(plain);
            let start = local.units.len();
            lay_atom(
                atom,
                style,
                left,
                width,
                &mut cursor,
                &mut pending,
                &mut local,
            )?;
            groups.push(Group {
                units: start..local.units.len(),
                plain,
                atom_end: cursor,
            });
        }
    }

    let outlines = decorations
        .iter()
        .filter(|paint| {
            matches!(
                paint,
                super::contracts::BoxPaint::Outline(_) | super::contracts::BoxPaint::OutlineLost
            )
        })
        .count();
    for _ in 0..outlines {
        sink.decorations
            .push(super::contracts::BoxPaint::OutlineLost);
    }

    let (shadow_records, shadows_lost) =
        decorations
            .iter()
            .fold((0_usize, 0_usize), |(records, lost), paint| match paint {
                super::contracts::BoxPaint::Shadow(record) => (
                    records.saturating_add(1),
                    lost.saturating_add(record.shadows().len()),
                ),
                super::contracts::BoxPaint::ShadowLost(count) => {
                    (records.saturating_add(1), lost.saturating_add(*count))
                }
                super::contracts::BoxPaint::Border(_)
                | super::contracts::BoxPaint::Fill(_)
                | super::contracts::BoxPaint::Outline(_)
                | super::contracts::BoxPaint::OutlineLost => (records, lost),
            });
    if shadows_lost > 0 {
        sink.decorations
            .push(super::contracts::BoxPaint::ShadowLost(shadows_lost));
    }
    let borders = decorations
        .len()
        .saturating_sub(outlines)
        .saturating_sub(shadow_records);
    if borders > 0 {
        sink.columns.borders = sink.columns.borders.saturating_add(borders);
    }
    let laid = units.take_units();
    let pieces = pieces_of(&groups, &laid);
    Ok(Canonical {
        units: laid.into_iter().map(Some).collect(),
        pieces,
    })
}

fn column_cells(
    canonical: &mut Canonical,
    columns: &[Vec<usize>],
    width: f32,
    gap: f32,
    keeps_leading_gap: bool,
) -> Result<(Vec<CellFlow>, f32), Error> {
    let mut cells: Vec<CellFlow> = Vec::with_capacity(columns.len());
    let mut height = 0.0_f32;
    for (index, pieces) in columns.iter().enumerate() {
        let dx = count_as_f32(index) * (width + gap);
        let mut units = Vec::new();
        for &piece in pieces {
            let Some(range) = canonical.pieces.get(piece).map(|p| p.units.clone()) else {
                continue;
            };
            for unit in range {
                if let Some(taken) = canonical.units.get_mut(unit).and_then(Option::take) {
                    units.push(taken);
                }
            }
        }
        let keeps = keeps_leading_gap && index == 0;
        let dy = match units.first() {
            Some(first) if !keeps => -first.top().get(),
            _ => 0.0,
        };
        let units = units
            .into_iter()
            .map(|unit| unit.translated(dx, dy))
            .collect::<Result<Vec<_>, Error>>()?;
        height = units.iter().map(bottom).fold(height, f32::max);
        cells.push(CellFlow::new(units));
    }
    Ok((cells, height))
}

fn rule_shades(
    rule: ColumnRule,
    per_column: &[Vec<usize>],
    left: f32,
    width: f32,
    gap: f32,
) -> Result<Vec<CellShade>, Error> {
    let mut shades = Vec::new();
    for (index, pair) in per_column.windows(2).enumerate() {
        if pair.iter().any(Vec::is_empty) {
            continue;
        }
        let centre = left + count_as_f32(index + 1) * width + count_as_f32(index) * gap + gap / 2.0;
        for (strip_left, strip_width) in rule.strips(centre) {
            shades.push(CellShade {
                left: Length::try_new(strip_left, "the left of a column rule")?,
                width: Length::try_new(strip_width, "the width of a column rule")?,
                colour: rule.colour(),
            });
        }
    }
    Ok(shades)
}

#[allow(
    clippy::too_many_arguments,
    reason = "the layout call mirrors the flex and table placement signatures it replaces at one call site"
)]
pub(super) fn place_columns(
    children: Vec<BoxNode>,
    style: &BoxStyle,
    count: usize,
    gap: f32,
    band: Band,
    left: f32,
    available: f32,
    rule: Option<ColumnRule>,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let atoms = atoms(children, style.white_space);
    pending.flush_into(cursor);
    if atoms.is_empty() {
        return Ok(());
    }

    let spacing = gap * count_as_f32(count.saturating_sub(1));
    let (count, width) = {
        let fitting = (available - spacing) / count_as_f32(count);
        if fitting > 0.0 {
            (count, fitting)
        } else {
            sink.columns.narrow = sink.columns.narrow.saturating_add(1);
            (1, available)
        }
    };

    let column_style = BoxStyle {
        band: Band::of(style.surface, left, width)?,

        ..style.clone()
    };
    let mut canonical = lay_canonical(atoms, &column_style, left, width, sink)?;
    let weights: Vec<f32> = canonical.pieces.iter().map(|piece| piece.weight).collect();

    let usable = sink.usable.get();
    let mut ragged = false;
    let mut unbalanced = false;
    for run in segments(&weights, count, usable) {
        let run_weights = weights.get(run.clone()).unwrap_or(&[]);
        let balance = balance(run_weights, count);
        unbalanced |= !balance.exact;
        let mut per_column: Vec<Vec<usize>> = (0..count).map(|_| Vec::new()).collect();
        for (offset, column) in balance.columns.into_iter().enumerate() {
            if let Some(slot) = per_column.get_mut(column) {
                slot.push(run.start.saturating_add(offset));
            }
        }
        ragged |= per_column.iter().any(Vec::is_empty);
        let keeps_leading_gap = run.start == 0;
        let (mut cells, height) =
            column_cells(&mut canonical, &per_column, width, gap, keeps_leading_gap)?;
        if height <= 0.0 {
            continue;
        }

        if let (Some(rule), Some(first)) = (rule, cells.first_mut()) {
            let shades = rule_shades(rule, &per_column, left, width, gap)?;
            *first = std::mem::replace(first, CellFlow::new(Vec::new())).with_shade(shades);
        }
        let row_top = *cursor;
        let emitted = emit_row(row_top, height, band, cells, sink)?;
        *cursor += emitted;
    }
    if unbalanced {
        sink.columns.unbalanced = sink.columns.unbalanced.saturating_add(1);
    }
    if ragged {
        sink.columns.unfilled = sink.columns.unfilled.saturating_add(1);
    }
    Ok(())
}

pub(crate) fn segments(weights: &[f32], count: usize, usable: f32) -> Vec<Range<usize>> {
    let mut runs = Vec::new();
    let mut start = 0_usize;
    while start < weights.len() {
        let mut end = start.saturating_add(1);
        while weights
            .get(start..=end)
            .is_some_and(|run| pack(run, count, usable).is_some())
        {
            end = end.saturating_add(1);
        }
        runs.push(start..end);
        start = end;
    }
    runs
}

fn emit_row(
    top: f32,
    height: f32,
    band: Band,
    cells: Vec<CellFlow>,
    sink: &mut Sink<'_>,
) -> Result<f32, Error> {
    if !UsableHeight::fits(height, sink.usable.get()) {
        sink.limited.rows = sink.limited.rows.saturating_add(1);
    }
    let outcome = FlowUnit::row_slices(
        Length::try_new(top, "the top of a column row")?,
        Length::try_new(height, "the height of a column row")?,
        band,
        cells,
        sink.usable,
    )?;
    Ok(match outcome {
        RowOutcome::Whole(row) => {
            sink.units.push(row)?;
            height
        }
        RowOutcome::Sliced(run) => {
            let extent = run.extent().get();
            sink.units.push_run(run)?;
            extent
        }
    })
}
