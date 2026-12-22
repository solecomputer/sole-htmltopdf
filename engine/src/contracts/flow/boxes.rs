use crate::contracts::{
    BorderEdges, Display, Edges, FlexAlign, FlexDirection, FlexFactor, FlexJustify, FontSize,
    Length, Rgb, Surface, TextAlign, Width,
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BoxMarker {
    pub(crate) content: MarkerContent,

    pub(crate) placement: crate::contracts::ListPosition,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MarkerContent {
    Glyph(MarkerGlyph),
    Pending {
        request: crate::contracts::ImageRequest,

        base: Option<std::path::PathBuf>,

        fallback: Option<MarkerGlyph>,
    },
    Placed(PlacedImage),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MarkerGlyph {
    pub(crate) text: String,
    pub(crate) authored_face: Option<crate::font::AuthoredFace>,
    pub(crate) shape: Option<crate::contracts::MarkerShape>,
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct BoxNode {
    pub(crate) link: Option<super::super::LinkTarget>,

    pub(crate) anchor: Option<crate::fragments::AnchorId>,

    pub content: InlineContent,
    pub font_size: FontSize,
    pub margin: Edges,

    pub(crate) auto_margins: super::super::AutoMargins,
    pub padding: Edges,

    pub border: BorderEdges,
    pub line_height: Length,

    pub(crate) column_count: Option<u32>,

    pub(crate) column_width: Option<Length>,

    pub(crate) column_gap: ColumnGapBox,

    pub width: Width,
    pub(crate) box_sizing: crate::contracts::BoxSizing,

    pub(crate) declared_cell_height: Option<f32>,

    pub(crate) column_span: crate::contracts::ColumnSpan,

    pub(crate) declared_table_height: Option<f32>,
    pub(crate) page_breaks: crate::contracts::PageBreaks,

    pub(crate) marker: Option<BoxMarker>,
    pub display: Display,
    pub(crate) flex_container: BoxFlexContainer,
    pub(crate) flex_item: BoxFlexItem,
    pub text_align: TextAlign,

    pub face: crate::metrics::Face,
    pub(crate) authored_face: Option<crate::font::AuthoredFace>,

    pub colour: Rgb,

    pub surface: Surface,

    pub paints: bool,
    pub children: Vec<BoxNode>,

    pub(crate) marks: crate::contracts::TextMarks,
    pub(crate) white_space: crate::contracts::WhiteSpace,

    pub(crate) min_width: Width,

    pub(crate) max_width: Width,
    pub(crate) table: crate::contracts::TableStyle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxFlexContainer {
    pub(crate) direction: FlexDirection,
    pub(crate) justify: FlexJustify,
    pub(crate) align_items: FlexAlign,
    pub(crate) row_gap: Length,
    pub(crate) column_gap: ColumnGapBox,
}

impl Default for BoxFlexContainer {
    fn default() -> Self {
        Self {
            direction: FlexDirection::Row,
            justify: FlexJustify::Start,
            align_items: FlexAlign::Stretch,
            row_gap: Length::ZERO,
            column_gap: ColumnGapBox::ZERO,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ColumnGapBox {
    Length(Length),

    Percent(crate::contracts::GapFraction),
}

impl ColumnGapBox {
    pub(crate) const ZERO: Self = Self::Length(Length::ZERO);

    #[must_use]
    pub(crate) fn resolve(self, content_width: f32) -> f32 {
        match self {
            Self::Length(length) => length.get(),

            Self::Percent(fraction) => (fraction.get() * content_width).max(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxFlexItem {
    pub(crate) grow: FlexFactor,
    pub(crate) shrink: FlexFactor,
    pub(crate) basis: BoxFlexBasis,
    pub(crate) align_self: Option<FlexAlign>,
}

impl Default for BoxFlexItem {
    fn default() -> Self {
        Self {
            grow: FlexFactor::ZERO,
            shrink: FlexFactor::ONE,
            basis: BoxFlexBasis::Auto,
            align_self: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum BoxFlexBasis {
    Auto,
    Content,
    Fixed(Length),
    Percent(f32),
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct BoxTree {
    pub root: BoxNode,

    pub canvas: Option<Rgb>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InlineContent {
    Empty,

    Text(String),

    ForcedBreak,

    Replaced(Box<crate::contracts::ImageRequest>),

    Vector(std::sync::Arc<crate::contracts::VectorGraphic>),

    Placed(PlacedImage),
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PlacedImage {
    pub asset: usize,

    pub width: f32,
    pub height: f32,

    pub acquired_scale: f32,
}
