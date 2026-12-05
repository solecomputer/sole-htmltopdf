use crate::contracts::{BoxNode, FontSize, Length, TextAlign};
use crate::metrics::Face;

pub(crate) use super::core::{emit_pieces, gather, tokenize};
pub(crate) use super::pieces::assemble;

pub(crate) struct Piece {
    pub(crate) run: usize,
    pub(crate) text: String,
    pub(crate) positioned: Option<crate::contracts::PositionedRun>,
    pub(crate) width: f32,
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
}

pub(crate) struct Run {
    pub(crate) link: Option<crate::contracts::LinkTarget>,
    pub(crate) text: String,
    pub(crate) face: Face,
    pub(crate) authored_face: Option<crate::font::AuthoredFace>,
    pub(crate) font_size: FontSize,
    pub(crate) line_height: Length,
    pub(crate) colour: crate::contracts::Rgb,
}

pub(crate) enum InlinePiece {
    Run(Run),

    Flex(Box<BoxNode>),

    Break,

    Image(
        crate::contracts::PlacedImage,
        Option<crate::contracts::LinkTarget>,
    ),
}

pub(crate) struct Token {
    pub(crate) run: usize,
    pub(crate) word: String,

    pub(crate) space_before: bool,

    pub(crate) space_owner: Option<usize>,

    pub(crate) space_run: Option<usize>,
    pub(crate) word_advance: f32,
    pub(crate) word_positioned: Option<crate::contracts::PositionedRun>,
    pub(crate) space_advance: f32,
    pub(crate) space_positioned: Option<crate::contracts::PositionedRun>,
}

pub(crate) use super::links::push_link_region;
