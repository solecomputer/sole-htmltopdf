use super::specified::SpecifiedDisplay;
use crate::contracts::{ComputedStyle, StyledNode};

#[must_use]
pub(super) fn basis(
    style: &ComputedStyle,
    inherited: &ComputedStyle,
    display: SpecifiedDisplay,
) -> ComputedStyle {
    let mut basis = style.clone();
    if matches!(display, SpecifiedDisplay::Contents) {
        basis.surface = inherited.surface;
        basis.surface_declared = false;
        basis.drawn_surface = inherited.drawn_surface;

        basis.marks.highlight = inherited.marks.highlight;
    }
    basis
}

#[must_use]
pub(super) fn settle(
    display: SpecifiedDisplay,
    tag: Option<&str>,
    diagnostics: &mut super::diagnostics::Diagnostics,
) -> SpecifiedDisplay {
    if matches!(display, SpecifiedDisplay::Contents) && tag == Some("html") {
        diagnostics
            .translated
            .record("display: contents on the root element is drawn as a block");
        return SpecifiedDisplay::Visible;
    }
    display
}

#[must_use]
pub(super) fn replaced(node: StyledNode) -> Vec<StyledNode> {
    if node.contents {
        node.children
    } else {
        vec![node]
    }
}
