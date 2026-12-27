use crate::contracts::{
    ComputedStyle, Dom, Error, FontSize, SpacingEdges, StyledNode, StyledTree, Warning,
};
use crate::css::{self, Declared, FlexContainerUpdate, FlexItemUpdate, Property, Sampled};
use crate::dom::{NON_RENDERED, Node, NodeKind};

mod admit;
mod anchors;
mod box_shadow;
mod cells;
mod contents;
mod core;
mod counters;
mod custom;
mod diagnostics;
mod generated;
mod hints;
mod initial;
mod list_facts;
mod precedence;
mod small_caps;
mod soft_hyphen;
mod specified;
mod underline;
mod walk;

pub(crate) use core::{
    cascade_in_environment, cascade_with_borrowed_sheets, cascade_with_supplied_sheets,
};

#[derive(Debug, Clone, Copy)]
pub(crate) struct CascadePolicy {
    pub(crate) links: crate::contracts::LinkPolicy,

    pub(crate) svg: crate::contracts::SvgDrawing,

    pub(crate) column_gaps: crate::contracts::PercentColumnGaps,
    pub(crate) box_widths: crate::contracts::BoxWidthRules,

    pub(crate) presentational_hints: crate::contracts::PresentationalHintRules,

    pub(crate) modern_sheet: crate::contracts::ModernSheetRules,
    pub(crate) table_height: crate::contracts::TableHeightRules,
}

use diagnostics::{Diagnostics, UNIMPLEMENTED_ATTRIBUTES, undrawn_meaning};
use initial::{INITIAL_FONT_SIZE, INITIAL_MARGIN};
use precedence::ordered_declarations;
use specified::{SpecifiedDisplay, SpecifiedEdges, SpecifiedPaint, apply};
use walk::Walk;
