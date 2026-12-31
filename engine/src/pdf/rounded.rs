use super::contracts::Paint;
use crate::contracts::RoundedOutline;
use pdf_writer::Content;

const CONTROL_REACH: f32 = 0.552_284_8;

const SHEET_REACH: f32 = 30_000.0;

pub(super) fn fill(content: &mut Content, outline: &RoundedOutline, paint: Paint) {
    content.save_state();
    super::colour::fill(content, paint);
    path(content, outline);
    content.fill_nonzero();
    content.restore_state();
}

pub(super) fn fill_shadow(
    content: &mut Content,
    hole: &RoundedOutline,
    layers: &[(RoundedOutline, crate::contracts::Opacity)],
    paint: Paint,
    states: &[&super::transparency::NamedState],
) -> usize {
    content.save_state();
    content.rect(
        -SHEET_REACH,
        -SHEET_REACH,
        2.0 * SHEET_REACH,
        2.0 * SHEET_REACH,
    );
    path(content, hole);
    content.clip_even_odd();
    content.end_path();
    let mut lost = 0_usize;
    for (outline, opacity) in layers {
        match super::transparency::open(content, *opacity, states) {
            Some(opened) => {
                super::colour::fill(content, paint);
                path(content, outline);
                content.fill_nonzero();
                if opened {
                    content.restore_state();
                }
            }
            None => lost += 1,
        }
    }
    content.restore_state();
    lost
}

pub(super) fn fill_ring(
    content: &mut Content,
    outer: &RoundedOutline,
    inner: &RoundedOutline,
    paint: Paint,
) {
    content.save_state();
    super::colour::fill(content, paint);
    path(content, outer);
    path(content, inner);
    content.fill_even_odd();
    content.restore_state();
}

#[derive(Clone, Copy)]
enum Leaves {
    Horizontally,

    Vertically,
}

pub(super) fn path(content: &mut Content, outline: &RoundedOutline) {
    let left = outline.x.get();
    let bottom = outline.y.get();
    let right = left + outline.width.get();
    let top = bottom + outline.height.get();
    let [first, second, third, fourth] = outline
        .radii
        .map(|(across, down)| (across.get(), down.get()));
    content.move_to(left + first.0, top);
    content.line_to(right - second.0, top);
    corner(
        content,
        (right - second.0, top),
        (right, top - second.1),
        Leaves::Horizontally,
    );
    content.line_to(right, bottom + third.1);
    corner(
        content,
        (right, bottom + third.1),
        (right - third.0, bottom),
        Leaves::Vertically,
    );
    content.line_to(left + fourth.0, bottom);
    corner(
        content,
        (left + fourth.0, bottom),
        (left, bottom + fourth.1),
        Leaves::Horizontally,
    );
    content.line_to(left, top - first.1);
    corner(
        content,
        (left, top - first.1),
        (left + first.0, top),
        Leaves::Vertically,
    );
    content.close_path();
}

fn corner(content: &mut Content, from: (f32, f32), to: (f32, f32), leaves: Leaves) {
    if from == to {
        return;
    }
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let (first, second) = match leaves {
        Leaves::Horizontally => (
            (from.0 + dx * CONTROL_REACH, from.1),
            (to.0, to.1 - dy * CONTROL_REACH),
        ),
        Leaves::Vertically => (
            (from.0, from.1 + dy * CONTROL_REACH),
            (to.0 - dx * CONTROL_REACH, to.1),
        ),
    };
    content.cubic_to(first.0, first.1, second.0, second.1, to.0, to.1);
}
