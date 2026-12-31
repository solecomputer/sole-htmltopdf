use crate::contracts::{FontSize, Length, PageSize, Rgb};

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub enum DisplayItem {
    RadialFill {
        outline: RoundedOutline,
        centre: (Length, Length),
        radii: (Length, Length),
        start: Rgb,
        end: Rgb,
    },
    Text {
        text: String,
        x: Length,
        y: Length,
        font_size: FontSize,
        face: crate::metrics::Face,
        positioned: Option<crate::contracts::PositionedRun>,

        colour: Rgb,

        clip: Option<PdfBand>,

        continued: bool,

        letter_spacing: f32,
        word_spacing: f32,
    },

    Image {
        asset: usize,
        x: Length,
        y: Length,
        width: Length,
        height: Length,

        opacity: crate::contracts::Opacity,
    },

    Vector {
        graphic: std::sync::Arc<crate::contracts::VectorGraphic>,
        x: Length,
        y: Length,
        width: Length,
        height: Length,

        opacity: crate::contracts::Opacity,
    },

    Rect {
        x: Length,
        y: Length,
        width: Length,
        height: Length,
        colour: Rgb,
    },

    RoundedFill {
        outline: RoundedOutline,
        colour: Rgb,
    },

    RoundedRing {
        outer: RoundedOutline,
        inner: RoundedOutline,
        colour: Rgb,
    },

    Shadow {
        hole: RoundedOutline,
        layers: Vec<(RoundedOutline, crate::contracts::Opacity)>,
        colour: Rgb,
    },

    Ring {
        x: Length,
        y: Length,
        diameter: Length,
        stroke: Length,
        colour: Rgb,
    },

    Wave {
        ribbon: WaveRibbon,
        colour: Rgb,
        clip: Option<PdfBand>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RoundedOutline {
    pub x: Length,
    pub y: Length,
    pub width: Length,
    pub height: Length,
    pub radii: [(Length, Length); 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct WaveRibbon {
    pub x: Length,
    pub width: Length,
    pub centre: Length,
    pub amplitude: Length,
    pub wavelength: Length,
    pub thickness: Length,
}

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct DisplayPage {
    pub items: Vec<DisplayItem>,
    pub(crate) links: Vec<PdfLink>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PdfLinkTarget {
    External(std::sync::Arc<str>),

    Destination(PdfDestination),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PdfDestination {
    pub(crate) page: usize,
    pub(crate) left: Length,

    pub(crate) top: Length,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PdfLink {
    pub(crate) target: PdfLinkTarget,
    pub(crate) x: Length,
    pub(crate) y: Length,
    pub(crate) width: Length,
    pub(crate) height: Length,
}

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct DisplayList {
    pub pages: Vec<DisplayPage>,
    pub page_size: PageSize,

    pub(crate) bookmarks: Vec<crate::bookmarks::BookmarkItem<PdfDestination>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PdfBand {
    pub y: Length,
    pub height: Length,
}
