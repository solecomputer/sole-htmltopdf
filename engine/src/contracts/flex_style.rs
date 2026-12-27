use super::Spacing;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FlexDirection {
    #[default]
    Row,
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum GridTracks<Minimum = TrackMinimum> {
    Fixed(std::num::NonZeroU16),
    Fit(Minimum),
    Fill(Minimum),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TrackMinimum(f32);

impl TrackMinimum {
    #[must_use]
    pub(crate) fn new(points: f32) -> Option<Self> {
        (points.is_finite() && points > 0.0).then_some(Self(points))
    }

    #[must_use]
    pub(crate) const fn get(self) -> f32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum FlexWrap {
    #[default]
    Nowrap,
    Wrap,

    Grid(GridTracks),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FlexJustify {
    #[default]
    Start,
    End,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FlexAlign {
    #[default]
    Stretch,
    Start,
    End,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum FlexBasis {
    #[default]
    Auto,
    Content,
    Fixed(Spacing),
    Percent(f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FlexFactor(f32);

impl FlexFactor {
    pub(crate) const ZERO: Self = Self(0.0);
    pub(crate) const ONE: Self = Self(1.0);

    pub(crate) fn new(value: f32) -> Option<Self> {
        (value.is_finite() && value >= 0.0).then_some(Self(value))
    }

    pub(crate) fn get(self) -> f32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FlexContainerStyle {
    pub(crate) grid_columns: Option<GridTracks>,
    pub(crate) direction: FlexDirection,
    pub(crate) wrap: FlexWrap,
    pub(crate) justify: FlexJustify,
    pub(crate) align_items: FlexAlign,
    pub(crate) row_gap: Spacing,
}

impl Default for FlexContainerStyle {
    fn default() -> Self {
        Self {
            grid_columns: None,
            direction: FlexDirection::Row,
            wrap: FlexWrap::Nowrap,
            justify: FlexJustify::Start,
            align_items: FlexAlign::Stretch,
            row_gap: Spacing::points(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FlexItemStyle {
    pub(crate) grow: FlexFactor,
    pub(crate) shrink: FlexFactor,
    pub(crate) basis: FlexBasis,
    pub(crate) align_self: Option<FlexAlign>,

    pub(crate) order: i32,
}

impl Default for FlexItemStyle {
    fn default() -> Self {
        Self {
            grow: FlexFactor::ZERO,
            shrink: FlexFactor::ONE,
            basis: FlexBasis::Auto,
            align_self: None,
            order: 0,
        }
    }
}
