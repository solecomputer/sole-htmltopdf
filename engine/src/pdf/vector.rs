use pdf_writer::Content;
use pdf_writer::types::{LineCapStyle, LineJoinStyle};

use super::colour;
use crate::contracts::{
    Length, LineCap, LineJoin, OutputColours, PathSegment, VectorGraphic, VectorShape,
};

pub(super) fn fill(
    content: &mut Content,
    graphic: &VectorGraphic,
    x: Length,
    y: Length,
    width: Length,
    height: Length,
    output: OutputColours,
) {
    content.save_state();

    content.rect(x.get(), y.get(), width.get(), height.get());
    content.clip_nonzero();
    content.end_path();
    content.transform(placement(
        graphic,
        x.get(),
        y.get(),
        width.get(),
        height.get(),
    ));
    for shape in graphic.shapes() {
        paint_shape(content, shape, output);
    }
    content.restore_state();
}

fn placement(graphic: &VectorGraphic, x: f32, y: f32, width: f32, height: f32) -> [f32; 6] {
    let (min_x, min_y, view_width, view_height) = match graphic.view() {
        Some(view) => (view.min_x(), view.min_y(), view.width(), view.height()),
        None => (0.0, 0.0, graphic.width(), graphic.height()),
    };
    let scale = (width / view_width).min(height / view_height);
    let across = (width - view_width * scale) / 2.0;
    let down = (height - view_height * scale) / 2.0;
    [
        scale,
        0.0,
        0.0,
        -scale,
        x + across - scale * min_x,
        y + height - down + scale * min_y,
    ]
}

fn paint_shape(content: &mut Content, shape: &VectorShape, output: OutputColours) {
    content.save_state();
    if let Some(fill) = shape.fill() {
        colour::fill(content, colour::select(fill, output));
    }
    if let Some(stroke) = shape.stroke() {
        colour::stroke(content, colour::select(stroke.colour(), output));
        content.set_line_width(stroke.width());
        content.set_line_cap(line_cap(stroke.cap()));
        content.set_line_join(line_join(stroke.join()));
        content.set_miter_limit(stroke.miter_limit());
    }
    for segment in shape.segments() {
        match segment {
            PathSegment::Move(point) => {
                content.move_to(point.x(), point.y());
            }
            PathSegment::Line(point) => {
                content.line_to(point.x(), point.y());
            }
            PathSegment::Cubic(first, second, end) => {
                content.cubic_to(
                    first.x(),
                    first.y(),
                    second.x(),
                    second.y(),
                    end.x(),
                    end.y(),
                );
            }
            PathSegment::Close => {
                content.close_path();
            }
        }
    }

    match (
        shape.fill().is_some(),
        shape.stroke().is_some(),
        shape.even_odd(),
    ) {
        (true, false, false) => content.fill_nonzero(),
        (true, false, true) => content.fill_even_odd(),
        (false, true, _) => content.stroke(),
        (true, true, false) => content.fill_nonzero_and_stroke(),
        (true, true, true) => content.fill_even_odd_and_stroke(),
        (false, false, _) => content.end_path(),
    };
    content.restore_state();
}

fn line_cap(cap: LineCap) -> LineCapStyle {
    match cap {
        LineCap::Butt => LineCapStyle::ButtCap,
        LineCap::Round => LineCapStyle::RoundCap,
        LineCap::Square => LineCapStyle::ProjectingSquareCap,
    }
}

fn line_join(join: LineJoin) -> LineJoinStyle {
    match join {
        LineJoin::Miter => LineJoinStyle::MiterJoin,
        LineJoin::Round => LineJoinStyle::RoundJoin,
        LineJoin::Bevel => LineJoinStyle::BevelJoin,
    }
}
