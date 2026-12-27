use super::ComputedStyle;
use super::walk::Walk;
use crate::contracts::{Display, ShadowInk, UsedShadow};

const LARGEST_POINTS: f32 = 10_000.0;

impl Walk<'_> {
    pub(super) fn box_shadows_of(&mut self, style: &ComputedStyle) -> Vec<UsedShadow> {
        if style.box_shadows.is_empty() || !style.visibility.paints() {
            return Vec::new();
        }
        let mut used = Vec::with_capacity(style.box_shadows.len());
        for spec in &style.box_shadows {
            let points = |length: crate::contracts::Spacing| {
                length
                    .resolve(style.font_size)
                    .ok()
                    .map(crate::contracts::Length::get)
                    .filter(|value| value.is_finite())
                    .map(|value| value.clamp(-LARGEST_POINTS, LARGEST_POINTS))
            };
            let (Some(dx), Some(dy), Some(blur), Some(spread)) = (
                points(spec.dx),
                points(spec.dy),
                points(spec.blur),
                points(spec.spread),
            ) else {
                self.diagnostics
                    .translated
                    .record("box-shadow: a length could not be resolved; that shadow is not drawn");
                continue;
            };
            let (ink, alpha) = match spec.ink {
                ShadowInk::Current => (style.colour, 1.0),
                ShadowInk::Opaque(rgb) => (rgb, 1.0),
                ShadowInk::Translucent { colour, alpha } => (colour, alpha),
            };
            let alpha = (alpha * style.opacity.get()).clamp(0.0, 1.0);
            let hidden = dx == 0.0 && dy == 0.0 && blur <= 0.0 && spread <= 0.0;
            if alpha > 0.0 && !hidden {
                used.push(UsedShadow {
                    dx,
                    dy,
                    blur: blur.max(0.0),
                    spread,
                    ink,
                    alpha,
                });
            }
        }

        if used.is_empty() {
            return used;
        }
        let unsupported = match style.display {
            Display::Block
            | Display::Flex
            | Display::InlineFlex
            | Display::InlineBlock
            | Display::Table => None,
            Display::Inline => Some("box-shadow on an inline element"),
            Display::RowGroup | Display::Row => Some("box-shadow on a table row or row group"),
            Display::Cell => Some("box-shadow on a table cell"),
            Display::ColumnGroup | Display::Column => Some("box-shadow on a table column"),
        };
        if let Some(what) = unsupported {
            self.diagnostics.unsupported.record(what);
            return Vec::new();
        }
        if self.in_band() {
            self.diagnostics
                .unsupported
                .record("box-shadow in page furniture");
            return Vec::new();
        }
        used
    }
}
