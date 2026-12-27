use super::{Fade, Rgb, RuleStyle};

const MOST: f32 = 1.0e6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxOutline {
    width: f32,
    colour: Rgb,
    offset: f32,
}

impl BoxOutline {
    #[must_use]
    pub(crate) fn try_new(style: RuleStyle, width: f32, colour: Rgb, offset: f32) -> Option<Self> {
        match style {
            RuleStyle::None => return None,
            RuleStyle::Solid | RuleStyle::Double => {}
        }
        (width.is_finite() && width > 0.0).then_some(Self {
            width: width.min(MOST),
            colour,
            offset: if offset.is_finite() {
                offset.clamp(-MOST, MOST)
            } else {
                0.0
            },
        })
    }

    #[must_use]
    pub(crate) fn width(self) -> f32 {
        self.width
    }

    #[must_use]
    pub(crate) fn colour(self) -> Rgb {
        self.colour
    }

    #[must_use]
    pub(crate) fn outward(self) -> f32 {
        self.offset + self.width
    }

    #[must_use]
    pub(crate) fn faded(self, fade: Fade) -> Self {
        Self {
            colour: fade.ink(self.colour),
            ..self
        }
    }
}
