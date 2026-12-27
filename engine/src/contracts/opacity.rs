use super::{Error, Rgb};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opacity(f32);

impl Opacity {
    pub const ONE: Self = Self(1.0);

    pub fn try_new(value: f32) -> Result<Self, Error> {
        if value.is_finite() {
            Ok(Self(value.clamp(0.0, 1.0)))
        } else {
            Err(Error::NonFiniteMeasurement { context: "opacity" })
        }
    }

    #[must_use]
    pub const fn get(self) -> f32 {
        self.0
    }

    #[must_use]
    pub fn is_one(self) -> bool {
        self == Self::ONE
    }

    #[must_use]
    pub(crate) fn key(self) -> u32 {
        self.0.to_bits()
    }
}

impl Default for Opacity {
    fn default() -> Self {
        Self::ONE
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fade {
    k: f32,
    t: (f32, f32, f32),
}

impl Fade {
    pub(crate) const IDENTITY: Self = Self {
        k: 1.0,
        t: (0.0, 0.0, 0.0),
    };

    #[must_use]
    pub(crate) fn then(self, opacity: Opacity, behind: Rgb) -> Self {
        if opacity.is_one() {
            return self;
        }
        let a = opacity.get();
        let (red, green, blue) = behind.channels();
        Self {
            k: a * self.k,
            t: (
                a * self.t.0 + (1.0 - a) * red,
                a * self.t.1 + (1.0 - a) * green,
                a * self.t.2 + (1.0 - a) * blue,
            ),
        }
    }

    #[must_use]
    pub(crate) fn ink(self, colour: Rgb) -> Rgb {
        if self.is_identity() {
            return colour;
        }
        let (red, green, blue) = colour.channels();
        let mix = |channel: f32, shift: f32| (self.k * channel + shift).clamp(0.0, 1.0);

        Rgb::try_new(
            mix(red, self.t.0),
            mix(green, self.t.1),
            mix(blue, self.t.2),
        )
        .unwrap_or(colour)
    }

    #[must_use]
    pub(crate) fn weight(self) -> Opacity {
        Opacity(self.k.clamp(0.0, 1.0))
    }

    #[must_use]
    pub(crate) fn is_identity(self) -> bool {
        self == Self::IDENTITY
    }
}

impl super::BorderSide {
    #[must_use]
    pub(crate) fn faded(self, fade: super::Fade) -> Self {
        match self {
            Self::None => Self::None,
            Self::Solid { width, colour } => Self::Solid {
                width,
                colour: fade.ink(colour),
            },
        }
    }
}

impl super::BorderEdges {
    #[must_use]
    pub(crate) fn faded(self, fade: super::Fade) -> Self {
        Self {
            top: self.top.faded(fade),
            right: self.right.faded(fade),
            bottom: self.bottom.faded(fade),
            left: self.left.faded(fade),
        }
    }
}

impl super::ComputedStyle {
    #[must_use]
    pub(crate) fn drawn_under_fade(mut self) -> Self {
        self.colour = self.fade.ink(self.colour);
        self.border = self.border.faded(self.fade);
        self.column_rule = self.column_rule.map(|rule| rule.faded(self.fade));
        self.outline = self.outline.map(|outline| outline.faded(self.fade));
        self.surface = self.drawn_surface;
        self
    }
}
