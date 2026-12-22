use super::contracts::Paint;
use crate::contracts::Length;
use pdf_writer::Content;

const CONTROL_REACH: f32 = 0.552_284_8;

pub(super) fn fill(
    content: &mut Content,
    (left, bottom): (Length, Length),
    diameter: Length,
    stroke: Length,
    paint: Paint,
) {
    let outer = diameter.get() / 2.0;
    let centre = (left.get() + outer, bottom.get() + outer);
    content.save_state();
    super::colour::fill(content, paint);
    circle(content, centre, outer);
    circle(content, centre, (outer - stroke.get()).max(0.0));
    content.fill_even_odd();
    content.restore_state();
}

fn circle(content: &mut Content, (across, up): (f32, f32), radius: f32) {
    let reach = radius * CONTROL_REACH;
    let (east, west) = (across + radius, across - radius);
    let (north, south) = (up + radius, up - radius);
    content.move_to(east, up);
    content.cubic_to(east, up + reach, across + reach, north, across, north);
    content.cubic_to(across - reach, north, west, up + reach, west, up);
    content.cubic_to(west, up - reach, across - reach, south, across, south);
    content.cubic_to(across + reach, south, east, up - reach, east, up);
    content.close_path();
}
