use crate::contracts::{BoxNode, FontSize, Length, TextAlign};
use crate::metrics::Face;

pub(crate) use super::core::{emit_pieces, gather};
pub(crate) use super::pieces::assemble;
pub(crate) use super::tokens::tokenize;

pub(crate) struct Piece {
    pub(crate) run: usize,
    pub(crate) text: String,
    pub(crate) positioned: Option<crate::contracts::PositionedRun>,
    pub(crate) width: f32,

    pub(crate) closing_space: Option<(usize, f32)>,
}

pub(crate) struct BoxStyle {
    pub(crate) link: Option<crate::contracts::LinkTarget>,
    pub(crate) face: Face,
    pub(crate) authored_face: Option<crate::font::AuthoredFace>,
    pub(crate) font_size: FontSize,
    pub(crate) line_height: Length,
    pub(crate) text_align: TextAlign,
    pub(crate) colour: crate::contracts::Rgb,
    pub(crate) surface: crate::contracts::Surface,

    pub(crate) band: crate::contracts::Band,
    pub(crate) marks: crate::contracts::TextMarks,
    pub(crate) white_space: crate::contracts::WhiteSpace,
    pub(crate) lines: crate::contracts::LineLimits,
}

pub(crate) struct Run {
    pub(crate) link: Option<crate::contracts::LinkTarget>,
    pub(crate) text: String,
    pub(crate) face: Face,
    pub(crate) authored_face: Option<crate::font::AuthoredFace>,
    pub(crate) font_size: FontSize,
    pub(crate) line_height: Length,
    pub(crate) colour: crate::contracts::Rgb,
    pub(crate) marks: crate::contracts::TextMarks,
    pub(crate) white_space: crate::contracts::WhiteSpace,

    pub(crate) picture: Option<super::pictures::Picture>,

    pub(crate) anchors: Vec<crate::fragments::AnchorId>,

    pub(crate) anchors_after: Vec<crate::fragments::AnchorId>,
}

#[allow(
    clippy::large_enum_variant,
    reason = "short-lived per-paragraph vector; boxing would allocate per run"
)]

pub(crate) enum InlinePiece {
    Run(Run),

    Flex(Box<BoxNode>),

    InlineBlock(Box<BoxNode>),

    Break,

    Image(super::pictures::Picture),

    Mark(crate::fragments::AnchorId),
}

pub(crate) struct Token {
    pub(crate) keep: bool,

    pub(crate) hang: f32,
    pub(crate) run: usize,
    pub(crate) word: String,

    pub(crate) space_before: bool,

    pub(crate) space_owner: Option<usize>,

    pub(crate) space_run: Option<usize>,
    pub(crate) word_advance: f32,
    pub(crate) word_positioned: Option<crate::contracts::PositionedRun>,
    pub(crate) space_advance: f32,
    pub(crate) space_positioned: Option<crate::contracts::PositionedRun>,

    pub(crate) marks_before: Vec<crate::fragments::AnchorId>,

    pub(crate) marks_after: Vec<crate::fragments::AnchorId>,
}

pub(crate) use super::links::push_link_region;
