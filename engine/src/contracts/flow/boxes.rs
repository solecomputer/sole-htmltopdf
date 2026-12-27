use crate::contracts::{
    BorderEdges, Display, Edges, FlexAlign, FlexDirection, FlexFactor, FlexJustify, FlexWrap,
    FontSize, Length, Rgb, Surface, TextAlign, Width,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ObjectFit {
    #[default]
    Fill,
    Contain,
    ScaleDown,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ObjectPosition {
    across: f32,
    down: f32,
}

impl ObjectPosition {
    #[must_use]
    pub(crate) fn new(across: f32, down: f32) -> Option<Self> {
        ((0.0..=1.0).contains(&across) && (0.0..=1.0).contains(&down))
            .then_some(Self { across, down })
    }

    #[must_use]
    pub(crate) fn offset(self, spare_width: f32, spare_height: f32) -> (f32, f32) {
        (spare_width * self.across, spare_height * self.down)
    }
}

impl Default for ObjectPosition {
    fn default() -> Self {
        Self {
            across: 0.5,
            down: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct PictureStyle {
    pub(crate) heights: PictureHeights,
    pub(crate) fit: ObjectFit,
    pub(crate) position: ObjectPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct PictureHeights {
    pub(crate) height: Width,
    pub(crate) min: Width,
    pub(crate) max: Width,
}

impl PictureHeights {
    pub(crate) const NONE: Self = Self {
        height: Width::Auto,
        min: Width::Auto,
        max: Width::Auto,
    };
}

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

    pub(crate) text_indent: f32,

    pub(crate) column_count: Option<u32>,

    pub(crate) column_width: Option<Length>,

    pub(crate) column_gap: ColumnGapBox,

    pub(crate) column_rule: Option<crate::contracts::ColumnRule>,

    pub(crate) outline: Option<crate::contracts::BoxOutline>,

    pub(crate) shadows: Vec<crate::contracts::UsedShadow>,

    pub width: Width,
    pub(crate) box_sizing: crate::contracts::BoxSizing,

    pub(crate) declared_cell_height: Option<f32>,

    pub(crate) column_span: crate::contracts::ColumnSpan,

    pub(crate) declared_table_height: Option<f32>,

    pub(crate) caption_side: Option<crate::contracts::CaptionSide>,
    pub(crate) page_breaks: crate::contracts::PageBreaks,

    pub(crate) marker: Option<BoxMarker>,
    pub display: Display,
    pub(crate) flex_container: BoxFlexContainer,
    pub(crate) flex_item: BoxFlexItem,
    pub text_align: TextAlign,
    pub text_align_last: Option<TextAlign>,

    pub face: crate::metrics::Face,
    pub(crate) authored_face: Option<crate::font::AuthoredFace>,

    pub colour: Rgb,

    pub surface: Surface,

    pub(crate) surface_declared: bool,

    pub paints: bool,
    pub children: Vec<BoxNode>,

    pub(crate) marks: crate::contracts::TextMarks,
    pub(crate) white_space: crate::contracts::WhiteSpace,
    pub(crate) tab_size: crate::contracts::TabSize,

    pub(crate) word_wrap: crate::contracts::WordWrap,

    pub(crate) min_width: Width,

    pub(crate) min_height: f32,

    pub(crate) picture_style: PictureStyle,

    pub(crate) border_radius: crate::contracts::RadiusSpec,

    pub(crate) max_width: Width,
    pub(crate) table: crate::contracts::TableStyle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxFlexContainer {
    pub(crate) direction: FlexDirection,
    pub(crate) wrap: FlexWrap,
    pub(crate) justify: FlexJustify,
    pub(crate) align_items: FlexAlign,
    pub(crate) row_gap: Length,
    pub(crate) column_gap: ColumnGapBox,
}

impl Default for BoxFlexContainer {
    fn default() -> Self {
        Self {
            direction: FlexDirection::Row,
            wrap: FlexWrap::Nowrap,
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

    pub(crate) natural: (f32, f32),

    pub width: f32,
    pub height: f32,

    pub acquired_scale: f32,
}
