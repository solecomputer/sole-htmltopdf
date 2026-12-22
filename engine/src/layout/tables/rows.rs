use super::contracts::RowFrame;
use super::grid::{GridEdge, GridSpan, grid_spans, spanned_width};
use crate::contracts::{BoxNode, CellFlow, Error, FlowUnit, FlowUnits, Length};
use crate::layout::blocks::{Collapse, place};
use crate::layout::contracts::{ColumnLosses, Decoration, Escapes, LineOverruns, OwnBorder, Sink};

#[must_use]
fn baseline_row(held: &[HeldCell], laid: &[(FlowUnits, f32)], height: f32) -> (f32, f32) {
    let row_baseline = held
        .iter()
        .filter_map(|cell| cell.baseline.distance())
        .fold(0.0_f32, f32::max);
    let mut grown = height;
    for (entry, cell) in laid.iter().zip(held) {
        if let Some(distance) = cell.baseline.distance() {
            grown = grown.max(row_baseline - distance + entry.1);
        }
    }
    (row_baseline, grown)
}

#[must_use = "the settled flows are the row's cells, placed"]
fn settle_cells(
    laid: Vec<(FlowUnits, f32)>,
    held: &mut [HeldCell],
    height: f32,
    row_baseline: f32,
    aligned: bool,
    unmeasured: &mut usize,
) -> Result<Vec<CellFlow>, Error> {
    let mut flows: Vec<CellFlow> = Vec::new();
    for ((local, own), cell) in laid.into_iter().zip(held.iter_mut()) {
        cell.shift = if aligned {
            shift_within_row(cell, own, height, row_baseline)
        } else {
            0.0
        };

        let top_aligned = match cell.baseline {
            BaselineSource::Unmeasured => true,
            BaselineSource::At(_) => !aligned,
            BaselineSource::NotBaseline => false,
        };
        if top_aligned {
            *unmeasured = unmeasured.saturating_add(1);
        }
        flows.push(retain_cell(local, cell.shift)?.with_shade(std::mem::take(&mut cell.shades)));
    }
    Ok(flows)
}

#[allow(
    clippy::too_many_lines,
    reason = "one row's cells, their decorations and the cursor advance are one sequence; the measuring flag adds one line to it, and splitting it would move the cursor out of the code that places it"
)]
pub(crate) fn place_row(
    cells: Vec<BoxNode>,
    surface: crate::contracts::Surface,
    frame: RowFrame<'_>,
    cursor: &mut f32,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let left = frame.left;
    let top = *cursor;
    let mut laid: Vec<(FlowUnits, f32)> = Vec::new();
    let mut height = 0.0_f32;
    let mut edge = GridEdge::first(left, frame.spacing);

    let mut held: Vec<HeldCell> = Vec::new();
    let spans = grid_spans(&cells);
    let row_columns = spans.last().map_or(0, |last| last.end());
    for (cell, slot) in cells.into_iter().zip(spans) {
        let x = edge.to(frame.widths, frame.spacing, slot.start())?;
        let column = spanned_width(frame.widths, slot, frame.spacing)?;

        let minimum = cell
            .declared_cell_height
            .map(|declared| cell_minimum(declared, &cell));
        let mut local = FlowUnits::new();
        let mut local_cursor = 0.0_f32;

        let mut fresh = Collapse::default();
        let border = cell.border;
        let align = cell.table.cell_align;
        let shade = cell_shades(cell.surface, surface, slot, frame, x, column)?;

        let inset_bottom = cell.padding.bottom.get() + cell.border.bottom.used_width();
        let mut inner = Vec::new();
        let mut cell_sink = Sink {
            sheet: sink.sheet,
            measuring: sink.measuring,
            escaped: sink.escaped,
            overrun: sink.overrun,
            refitted: sink.refitted,
            limited: sink.limited,
            breaks: None,
            units: &mut local,

            usable: sink.usable,
            decorations: &mut inner,
            ignored_borders: sink.ignored_borders,
            unmeasured_baselines: sink.unmeasured_baselines,
            not_enclosing: sink.not_enclosing,

            trimmed_leading: sink.trimmed_leading,
            columns: sink.columns,
        };
        place(
            cell,
            crate::contracts::UsableWidth::span(x, column)?,
            &mut local_cursor,
            &mut fresh,
            &mut cell_sink,
            OwnBorder::CallerRecords,
        )?;
        fresh.flush_into(&mut local_cursor);
        let baseline = if align == crate::contracts::CellAlign::Baseline {
            baseline_source(local.as_slice(), local_cursor - inset_bottom)
        } else {
            BaselineSource::NotBaseline
        };
        laid.push((local, local_cursor));
        held.push(HeldCell {
            align,
            shift: 0.0,
            shades: shade,
            baseline,
            left: x,
            width: column,
            border,
            inner,
        });
        height = height.max(local_cursor).max(minimum.unwrap_or(0.0));
    }

    let (row_baseline, grown) = baseline_row(&held, &laid, height);
    height = grown;

    height = height.max(frame.minimum);
    let aligned = crate::contracts::UsableHeight::fits(height, sink.usable.get());

    if !aligned {
        sink.limited.rows = sink.limited.rows.saturating_add(1);
    }
    let flows = settle_cells(
        laid,
        &mut held,
        height,
        row_baseline,
        aligned,
        sink.unmeasured_baselines,
    )?;

    let row_end = edge.to(frame.widths, frame.spacing, row_columns)?;
    let band_width = (row_end - frame.spacing - (left + frame.spacing)).max(0.0);
    let outcome = FlowUnit::row_slices(
        Length::try_new(top, "the top of a row")?,
        Length::try_new(height, "the height of a row")?,
        crate::contracts::Band::of(surface, left + frame.spacing, band_width)?,
        flows,
        sink.usable,
    )?;

    let (members, emitted, mapping) = match outcome {
        crate::contracts::RowOutcome::Whole(row) => {
            sink.units.push(row)?;
            (vec![sink.units.len().saturating_sub(1)], height, None)
        }
        crate::contracts::RowOutcome::Sliced(run) => {
            let extent = run.extent().get();
            let (range, placement) = sink.units.push_run(run)?;
            (range.collect(), extent, Some(placement))
        }
    };
    attach_cell_decorations(held, &members, mapping.as_ref(), top, emitted, sink)?;

    *cursor += emitted;
    Ok(())
}

#[derive(Default)]
struct ScratchTallies {
    units: FlowUnits,
    escaped: Escapes,
    overrun: LineOverruns,
    refitted: (usize, f32),
    limited: crate::contracts::ShortestLimits,
    decorations: Vec<crate::layout::BoxPaint>,
    ignored_borders: usize,
    columns: ColumnLosses,
    unmeasured_baselines: usize,
    not_enclosing: usize,
    trimmed_leading: (usize, f32),
}

impl ScratchTallies {
    fn sink(
        &mut self,
        usable: crate::contracts::UsableHeight,
        sheet: crate::contracts::UsableWidth,
    ) -> Sink<'_> {
        Sink {
            units: &mut self.units,
            usable,
            sheet,
            measuring: true,
            escaped: &mut self.escaped,
            overrun: &mut self.overrun,
            refitted: &mut self.refitted,
            limited: &mut self.limited,
            breaks: None,
            decorations: &mut self.decorations,
            ignored_borders: &mut self.ignored_borders,
            columns: &mut self.columns,
            unmeasured_baselines: &mut self.unmeasured_baselines,
            not_enclosing: &mut self.not_enclosing,
            trimmed_leading: &mut self.trimmed_leading,
        }
    }
}

pub(crate) fn natural_row_height(
    cells: &[BoxNode],
    surface: crate::contracts::Surface,
    widths: &[f32],
    spacing: f32,
    sink: &Sink<'_>,
) -> Result<f32, Error> {
    let mut tallies = ScratchTallies::default();
    let mut scratch = tallies.sink(crate::contracts::UsableHeight::unbounded(), sink.sheet);
    let mut cursor = 0.0_f32;
    let frame = RowFrame {
        left: 0.0,
        widths,
        spacing,
        minimum: 0.0,
        surfaces: &[],
    };
    place_row(cells.to_vec(), surface, frame, &mut cursor, &mut scratch)?;
    Ok(cursor)
}

fn cell_minimum(declared: f32, cell: &BoxNode) -> f32 {
    match cell.box_sizing {
        crate::contracts::BoxSizing::BorderBox => declared,
        crate::contracts::BoxSizing::ContentBox => {
            declared
                + cell.padding.top.get()
                + cell.padding.bottom.get()
                + cell.border.top.used_width()
                + cell.border.bottom.used_width()
        }
    }
}

fn cell_shades(
    cell: crate::contracts::Surface,
    row: crate::contracts::Surface,
    place: GridSpan,
    frame: RowFrame<'_>,
    left: f32,
    width: f32,
) -> Result<Vec<crate::contracts::CellShade>, Error> {
    use crate::contracts::Surface;
    if cell != row {
        return Ok(match cell {
            Surface::Colour(colour) => vec![crate::contracts::CellShade {
                left: Length::try_new(left, "the left of a cell")?,
                width: Length::try_new(width, "the width of a cell")?,
                colour,
            }],
            Surface::Canvas => Vec::new(),
        });
    }
    if frame.surfaces.is_empty() || place.columns() == 1 {
        return Ok(Vec::new());
    }

    let mut runs: Vec<(Surface, f32, f32)> = Vec::new();
    let mut edge = left;
    for column in place.start()..place.end() {
        let column_width = *frame.widths.get(column).ok_or(Error::InvariantBroken {
            context: "a spanning cell paints columns the grid does not hold",
        })?;
        let surface = frame
            .surfaces
            .get(column)
            .copied()
            .unwrap_or(Surface::Canvas);
        match runs.last_mut() {
            Some((run, _, run_width)) if *run == surface => {
                *run_width += frame.spacing + column_width;
            }
            _ => runs.push((surface, edge, column_width)),
        }
        edge += column_width + frame.spacing;
    }
    let mut shades = Vec::new();
    for (surface, run_left, run_width) in runs {
        match surface {
            Surface::Colour(colour) if surface != row => shades.push(crate::contracts::CellShade {
                left: Length::try_new(run_left, "the left of a cell")?,
                width: Length::try_new(run_width, "the width of a cell")?,
                colour,
            }),
            Surface::Colour(_) | Surface::Canvas => {}
        }
    }
    Ok(shades)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum BaselineSource {
    NotBaseline,

    At(f32),

    Unmeasured,
}

impl BaselineSource {
    #[must_use]
    fn distance(self) -> Option<f32> {
        match self {
            Self::At(distance) => Some(distance),
            Self::NotBaseline | Self::Unmeasured => None,
        }
    }
}

#[must_use]
fn baseline_source(units: &[FlowUnit], content_bottom: f32) -> BaselineSource {
    for unit in units {
        match unit.kind() {
            crate::contracts::UnitKind::Line => {
                if let Some(baseline) = unit.baseline() {
                    return BaselineSource::At(baseline.get());
                }
            }
            crate::contracts::UnitKind::Image | crate::contracts::UnitKind::BoxAnchor => {}
            crate::contracts::UnitKind::Row
            | crate::contracts::UnitKind::FlexLine
            | crate::contracts::UnitKind::RowSlice => return BaselineSource::Unmeasured,
        }
    }
    BaselineSource::At(content_bottom)
}

#[must_use]
fn shift_within_row(cell: &HeldCell, own: f32, height: f32, row_baseline: f32) -> f32 {
    match cell.align.offset(height - own) {
        Some(shift) => shift,
        None => match cell.baseline {
            BaselineSource::At(distance) => row_baseline - distance,
            BaselineSource::NotBaseline | BaselineSource::Unmeasured => 0.0,
        },
    }
}

struct HeldCell {
    left: f32,
    width: f32,
    border: crate::contracts::BorderEdges,
    align: crate::contracts::CellAlign,
    shades: Vec<crate::contracts::CellShade>,

    baseline: BaselineSource,

    shift: f32,

    inner: Vec<crate::layout::contracts::BoxPaint>,
}

fn retain_cell(local: FlowUnits, shift: f32) -> Result<CellFlow, Error> {
    let units = local.into_units();
    Ok(CellFlow::new(
        units
            .into_iter()
            .map(|unit| unit.rebased(shift))
            .collect::<Result<_, _>>()?,
    ))
}

fn attach_cell_decorations(
    held: Vec<HeldCell>,
    members: &[usize],
    mapping: Option<&crate::contracts::RowPlacement>,
    top: f32,
    emitted: f32,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    for (index, cell) in held.into_iter().enumerate() {
        let shift = cell.shift;
        for decoration in cell.inner {
            let (named, offset) = match mapping {
                Some(run) => {
                    let slices = run.slices_of(index, decoration.members());
                    let moved_as_one = slices.len() == 1;
                    let offset = if moved_as_one {
                        run.delta_of(index, decoration.members()).unwrap_or(top)
                    } else {
                        top
                    };
                    (slices, offset)
                }
                None => (members.to_vec(), top),
            };

            match decoration.rebased(offset + shift, &named, sink.units) {
                Ok(rebased) => sink.decorations.push(rebased),
                Err(Error::DecorationExtentDisagreesWithMembers { .. }) => {
                    *sink.not_enclosing = sink.not_enclosing.saturating_add(1);
                }
                Err(other) => return Err(other),
            }
        }

        if cell.border.any() {
            match Decoration::new(
                Some(Length::try_new(top, "a cell decoration's top")?),
                Length::try_new(top + emitted, "a cell decoration's bottom")?,
                Length::try_new(cell.left, "a cell decoration's left")?,
                Length::try_new(cell.width, "a cell decoration's width")?,
                cell.border,
                members.to_vec(),
                sink.units,
            ) {
                Ok(decoration) => sink
                    .decorations
                    .push(crate::layout::contracts::BoxPaint::Border(decoration)),
                Err(Error::DecorationExtentDisagreesWithMembers { .. }) => {
                    *sink.not_enclosing = sink.not_enclosing.saturating_add(1);
                }
                Err(other) => return Err(other),
            }
        }
    }

    Ok(())
}
