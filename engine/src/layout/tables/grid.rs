use crate::contracts::{BoxNode, Error};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GridSpan {
    start: usize,
    columns: usize,
}

impl GridSpan {
    #[must_use]
    pub(crate) const fn start(self) -> usize {
        self.start
    }

    #[must_use]
    pub(crate) const fn columns(self) -> usize {
        self.columns
    }

    #[must_use]
    pub(crate) const fn end(self) -> usize {
        self.start.saturating_add(self.columns)
    }
}

#[must_use]
pub(crate) fn grid_spans(cells: &[BoxNode]) -> Vec<GridSpan> {
    let mut start = 0_usize;
    cells
        .iter()
        .map(|cell| {
            let span = GridSpan {
                start,
                columns: cell.column_span.get(),
            };
            start = span.end();
            span
        })
        .collect()
}

#[must_use]
pub(crate) fn grid_width(cells: &[BoxNode]) -> usize {
    cells.iter().fold(0_usize, |end, cell| {
        end.saturating_add(cell.column_span.get())
    })
}

#[must_use]
pub(crate) fn inner_spacing(columns: usize, spacing: f32) -> f32 {
    (1..columns).fold(0.0_f32, |total, _| total + spacing)
}

pub(crate) fn spanned_width(widths: &[f32], place: GridSpan, spacing: f32) -> Result<f32, Error> {
    let covered = widths
        .get(place.start()..place.end())
        .ok_or(Error::InvariantBroken {
            context: "a cell covers grid columns that the grid does not hold",
        })?;
    Ok(covered.iter().sum::<f32>() + inner_spacing(place.columns(), spacing))
}

pub(crate) struct GridEdge {
    column: usize,
    x: f32,
}

impl GridEdge {
    #[must_use]
    pub(crate) const fn first(left: f32, spacing: f32) -> Self {
        Self {
            column: 0,
            x: left + spacing,
        }
    }

    pub(crate) fn to(&mut self, widths: &[f32], spacing: f32, start: usize) -> Result<f32, Error> {
        if start < self.column {
            return Err(Error::InvariantBroken {
                context: "a row's cells come out of grid order",
            });
        }
        while self.column < start {
            let width = widths.get(self.column).ok_or(Error::InvariantBroken {
                context: "a cell starts past the grid",
            })?;
            self.x += *width + spacing;
            self.column += 1;
        }
        Ok(self.x)
    }
}
