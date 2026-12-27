use super::units::FlowUnits;
use crate::contracts::Length;

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct FragmentTree {
    pub units: FlowUnits,

    pub(crate) decorations: Vec<crate::layout::BoxPaint>,

    pub(crate) borders_on_rows: usize,

    pub(crate) flattened: bool,

    pub(crate) columns: crate::layout::ColumnLosses,

    pub(crate) unmeasured_baselines: usize,

    pub(crate) borders_not_enclosing: usize,

    pub(crate) radius_declared: usize,

    pub(crate) trimmed_leading: (usize, f32),

    pub(crate) escaped: crate::layout::Escapes,

    pub(crate) overrun: crate::layout::LineOverruns,

    pub(crate) refitted: (usize, f32),

    pub(crate) limited: crate::contracts::ShortestLimits,

    pub(crate) breaks: crate::layout::Breaks,

    pub canvas: Option<crate::contracts::Rgb>,
    pub content_height: Length,
}
