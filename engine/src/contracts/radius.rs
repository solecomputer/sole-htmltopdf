use super::{FontSize, Spacing};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RadiusLength {
    Length(Spacing),
    Percent(f32),
}

impl RadiusLength {
    pub(crate) const ZERO: Self = Self::Length(Spacing::ZERO);

    fn is_zero(self) -> bool {
        match self {
            Self::Length(length) => length.is_zero(),
            Self::Percent(percent) => percent <= 0.0,
        }
    }

    pub(crate) fn new_length(length: Spacing) -> Option<Self> {
        (!length.is_negative()).then_some(Self::Length(length))
    }

    pub(crate) fn new_percent(percent: f32) -> Option<Self> {
        (percent.is_finite() && percent >= 0.0).then_some(Self::Percent(percent))
    }

    fn points(self, font_size: FontSize, extent: f32) -> f32 {
        match self {
            Self::Length(length) => length
                .resolve(font_size)
                .map_or(crate::css::MAX_LENGTH_POINTS, crate::contracts::Length::get),
            Self::Percent(percent) => extent * percent / 100.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CornerSpec {
    pub(crate) horizontal: RadiusLength,
    pub(crate) vertical: RadiusLength,
}

impl CornerSpec {
    pub(crate) const SQUARE: Self = Self {
        horizontal: RadiusLength::ZERO,
        vertical: RadiusLength::ZERO,
    };

    fn is_square(self) -> bool {
        self.horizontal.is_zero() || self.vertical.is_zero()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RadiusSpec {
    pub(crate) top_left: CornerSpec,
    pub(crate) top_right: CornerSpec,
    pub(crate) bottom_right: CornerSpec,
    pub(crate) bottom_left: CornerSpec,
}

impl RadiusSpec {
    pub(crate) const SQUARE: Self = Self {
        top_left: CornerSpec::SQUARE,
        top_right: CornerSpec::SQUARE,
        bottom_right: CornerSpec::SQUARE,
        bottom_left: CornerSpec::SQUARE,
    };

    pub(crate) const fn set(&mut self, corner: Corner, value: CornerSpec) {
        match corner {
            Corner::TopLeft => self.top_left = value,
            Corner::TopRight => self.top_right = value,
            Corner::BottomRight => self.bottom_right = value,
            Corner::BottomLeft => self.bottom_left = value,
        }
    }

    pub(crate) fn is_square(self) -> bool {
        [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ]
        .into_iter()
        .all(CornerSpec::is_square)
    }
}

impl Default for RadiusSpec {
    fn default() -> Self {
        Self::SQUARE
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct UsedCorner {
    horizontal: f32,
    vertical: f32,
}

impl UsedCorner {
    const SQUARE: Self = Self {
        horizontal: 0.0,
        vertical: 0.0,
    };

    fn of(spec: CornerSpec, font_size: FontSize, width: f32, height: f32) -> Self {
        let horizontal = spec.horizontal.points(font_size, width);
        let vertical = spec.vertical.points(font_size, height);

        if horizontal.is_finite() && vertical.is_finite() && horizontal > 0.0 && vertical > 0.0 {
            Self {
                horizontal,
                vertical,
            }
        } else {
            Self::SQUARE
        }
    }

    fn scaled(self, factor: f32) -> Self {
        Self {
            horizontal: self.horizontal * factor,
            vertical: self.vertical * factor,
        }
    }

    pub(crate) fn inset(self, across: f32, down: f32) -> Self {
        let horizontal = (self.horizontal - across).max(0.0);
        let vertical = (self.vertical - down).max(0.0);
        if horizontal > 0.0 && vertical > 0.0 {
            Self {
                horizontal,
                vertical,
            }
        } else {
            Self::SQUARE
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct UsedRadii {
    top_left: UsedCorner,
    top_right: UsedCorner,
    bottom_right: UsedCorner,
    bottom_left: UsedCorner,
}

impl UsedRadii {
    pub(crate) fn resolve(
        spec: RadiusSpec,
        font_size: FontSize,
        width: f32,
        height: f32,
    ) -> Option<Self> {
        let corner = |spec| UsedCorner::of(spec, font_size, width, height);
        let (tl, tr, br, bl) = (
            corner(spec.top_left),
            corner(spec.top_right),
            corner(spec.bottom_right),
            corner(spec.bottom_left),
        );
        let limit = |extent: f32, sum: f32| (sum > 0.0).then(|| extent / sum);
        let factor = [
            limit(width, tl.horizontal + tr.horizontal),
            limit(width, bl.horizontal + br.horizontal),
            limit(height, tl.vertical + bl.vertical),
            limit(height, tr.vertical + br.vertical),
        ]
        .into_iter()
        .flatten()
        .fold(1.0_f32, f32::min);

        if !(factor.is_finite() && factor > 0.0) {
            return None;
        }
        let used = Self {
            top_left: tl.scaled(factor),
            top_right: tr.scaled(factor),
            bottom_right: br.scaled(factor),
            bottom_left: bl.scaled(factor),
        };
        (!used.is_square()).then_some(used)
    }

    fn is_square(self) -> bool {
        [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ]
        .into_iter()
        .all(|corner| corner == UsedCorner::SQUARE)
    }

    pub(crate) fn inset(self, width: f32) -> Self {
        Self {
            top_left: self.top_left.inset(width, width),
            top_right: self.top_right.inset(width, width),
            bottom_right: self.bottom_right.inset(width, width),
            bottom_left: self.bottom_left.inset(width, width),
        }
    }

    pub(crate) fn grown(self, by: f32) -> Option<Self> {
        let grow = |corner: UsedCorner| {
            if corner == UsedCorner::SQUARE {
                corner
            } else {
                corner.inset(-by, -by)
            }
        };
        let used = Self {
            top_left: grow(self.top_left),
            top_right: grow(self.top_right),
            bottom_right: grow(self.bottom_right),
            bottom_left: grow(self.bottom_left),
        };
        (!used.is_square()).then_some(used)
    }

    pub(crate) fn corners(self) -> [(f32, f32); 4] {
        [
            self.top_left,
            self.top_right,
            self.bottom_right,
            self.bottom_left,
        ]
        .map(|corner| (corner.horizontal, corner.vertical))
    }
}
