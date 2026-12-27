use super::{Fade, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RuleStyle {
    None,
    Solid,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RuleParts {
    pub(crate) style: RuleStyle,
    pub(crate) width: f32,
    pub(crate) colour: Option<Rgb>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RuleKind {
    Solid,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ColumnRule {
    kind: RuleKind,
    width: f32,
    colour: Rgb,
}

impl ColumnRule {
    #[must_use]
    pub(crate) fn try_new(style: RuleStyle, width: f32, colour: Rgb) -> Option<Self> {
        let kind = match style {
            RuleStyle::None => return None,
            RuleStyle::Solid => RuleKind::Solid,
            RuleStyle::Double => RuleKind::Double,
        };
        (width.is_finite() && width > 0.0).then_some(Self {
            kind,
            width,
            colour,
        })
    }

    #[must_use]
    pub(crate) fn colour(self) -> Rgb {
        self.colour
    }

    #[must_use]
    pub(crate) fn faded(self, fade: Fade) -> Self {
        Self {
            colour: fade.ink(self.colour),
            ..self
        }
    }

    #[must_use]
    pub(crate) fn strips(self, centre: f32) -> Vec<(f32, f32)> {
        let left = centre - self.width / 2.0;
        match self.kind {
            RuleKind::Solid => vec![(left, self.width)],
            RuleKind::Double => {
                let third = self.width / 3.0;
                vec![(left, third), (left + 2.0 * third, third)]
            }
        }
    }
}
