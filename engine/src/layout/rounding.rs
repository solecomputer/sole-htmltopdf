use super::contracts::{BoxPaint, RoundedBox};
use crate::contracts::{BorderEdges, FlowUnits, FontSize, RadiusSpec, UsedRadii};

const TOLERANCE: f32 = 0.01;

#[derive(Clone, Copy)]
pub(super) struct RoundingAsk {
    pub(super) spec: RadiusSpec,
    pub(super) font_size: FontSize,

    pub(super) plain: bool,
    pub(super) padding_top: f32,
    pub(super) padding_bottom: f32,
}

pub(super) struct Placed<'a> {
    pub(super) border: BorderEdges,
    pub(super) units: &'a FlowUnits,

    pub(super) members: &'a [usize],

    pub(super) inside: &'a [BoxPaint],
    pub(super) id: usize,
    pub(super) width: f32,
    pub(super) top: f32,
    pub(super) bottom: f32,
}

pub(super) fn decide(
    ask: Option<&RoundingAsk>,
    page_level: bool,
    placed: &Placed<'_>,
) -> Option<RoundedBox> {
    let ask = ask.filter(|ask| ask.plain && page_level && !ask.spec.is_square())?;
    let border = placed.border;
    if border.any()
        && !(border.top == border.right && border.top == border.bottom && border.top == border.left)
    {
        return None;
    }

    let height = placed.bottom - placed.top;
    let radii = UsedRadii::resolve(ask.spec, ask.font_size, placed.width, height)?;
    let top_clear = border.top.used_width() + ask.padding_top;
    let bottom_clear = border.bottom.used_width() + ask.padding_bottom;
    let reach = |first: (f32, f32), second: (f32, f32)| first.1.max(second.1);
    let [tl, tr, br, bl] = radii.corners();
    if reach(tl, tr) > top_clear + TOLERANCE || reach(bl, br) > bottom_clear + TOLERANCE {
        return None;
    }
    let content_top = placed.top + top_clear;
    let content_bottom = placed.bottom - bottom_clear;

    let within = |top: f32, bottom: f32| {
        top >= content_top - TOLERANCE && bottom <= content_bottom + TOLERANCE
    };
    let clear = placed.members.iter().all(|index| {
        placed.units.as_slice().get(*index).is_some_and(|unit| {
            within(unit.top().get(), unit.top().get() + unit.height().get())
                && unit.fragments().iter().all(|fragment| {
                    fragment
                        .rules
                        .as_ref()
                        .and_then(|rules| rules.behind(fragment.font_size.get()))
                        .is_none_or(|strip| {
                            let top = fragment.y.get() + strip.below_baseline;
                            within(top, top + strip.height)
                        })
                })
        })
    });
    let inside_clear = placed.inside.iter().all(|paint| {
        paint.vertical().is_none_or(|(top, bottom)| {
            top >= content_top - TOLERANCE && bottom <= content_bottom + TOLERANCE
        })
    });
    (clear && inside_clear).then(|| RoundedBox::new(placed.id, radii, placed.top, placed.bottom))
}
