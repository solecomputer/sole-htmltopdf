use super::Spacing;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BorderModel {
    #[default]
    Separate,
    Collapse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum CellAlign {
    Top,
    #[default]
    Middle,
    Bottom,
    Baseline,
}

impl CellAlign {
    #[must_use]
    pub(crate) fn offset(self, free: f32) -> Option<f32> {
        match self {
            Self::Top => Some(0.0),
            Self::Middle => Some(free.max(0.0) / 2.0),
            Self::Bottom => Some(free.max(0.0)),
            Self::Baseline => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum EmptyCells {
    #[default]
    Show,
    Hide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum CaptionSide {
    #[default]
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TableStyle {
    pub(crate) layout: super::TableLayout,
    pub(crate) borders: BorderModel,
    pub(crate) spacing_across: Spacing,
    pub(crate) spacing_down: Spacing,
    pub(crate) cell_align: CellAlign,
    pub(crate) empty_cells: EmptyCells,
    pub(crate) caption_side: CaptionSide,
}

pub(crate) const DEFAULT_CELL_SPACING: f32 = 1.5;

impl Default for TableStyle {
    fn default() -> Self {
        Self {
            layout: super::TableLayout::Auto,
            borders: BorderModel::Separate,
            spacing_across: Spacing::points(DEFAULT_CELL_SPACING),
            spacing_down: Spacing::points(DEFAULT_CELL_SPACING),
            cell_align: CellAlign::Middle,
            empty_cells: EmptyCells::Show,
            caption_side: CaptionSide::Top,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ColumnSpan(usize);

impl ColumnSpan {
    pub(crate) const MAX: usize = 1000;

    pub(crate) const ONE: Self = Self(1);

    #[must_use]
    pub(crate) const fn clamped(count: usize) -> Self {
        if count < 1 {
            Self(1)
        } else if count > Self::MAX {
            Self(Self::MAX)
        } else {
            Self(count)
        }
    }

    #[must_use]
    pub(crate) const fn get(self) -> usize {
        self.0
    }
}
