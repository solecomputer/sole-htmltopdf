use crate::contracts::BoxNode;

pub(crate) struct Row {
    pub(crate) surface: crate::contracts::Surface,

    pub(crate) anchors: Vec<crate::fragments::AnchorId>,
    pub(crate) cells: Vec<BoxNode>,

    pub(crate) before: crate::contracts::PageBreak,
    pub(crate) after: crate::contracts::PageBreak,
}

#[derive(Clone, Copy)]
pub(crate) struct RowFrame<'a> {
    pub(crate) left: f32,
    pub(crate) widths: &'a [f32],
    pub(crate) spacing: f32,
    pub(crate) minimum: f32,

    pub(crate) surfaces: &'a [crate::contracts::Surface],
}
