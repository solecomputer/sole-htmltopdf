#[must_use]
pub(super) fn bounded_width(available: f32, max: Option<f32>, min: Option<f32>) -> f32 {
    let capped = max.map_or(available, |cap| available.min(cap));
    min.map_or(capped, |floor| capped.max(floor))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FixedSides {
    pub(super) left: f32,
    pub(super) right: f32,
}

#[must_use]
pub(super) fn resolved_left_margin(
    container: f32,
    used: f32,
    insets: f32,
    fixed: FixedSides,
    auto: crate::contracts::AutoMargins,
) -> f32 {
    use crate::contracts::PageEdge;
    let free = (container - (used + insets) - fixed.left - fixed.right).max(0.0);
    match (auto.get(PageEdge::Left), auto.get(PageEdge::Right)) {
        (true, true) => free / 2.0,
        (true, false) => free,
        (false, _) => fixed.left,
    }
}
