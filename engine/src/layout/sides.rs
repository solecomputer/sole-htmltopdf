use crate::contracts::{BorderSide, Rgb};

use super::Decoration;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Side {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) colour: Rgb,
}

pub(crate) fn sides_of(decoration: &Decoration) -> Vec<Side> {
    let border = decoration.border();
    let (left, width) = (decoration.left().get(), decoration.width().get());
    let (top, height) = (decoration.top().get(), decoration.height().get());
    let mut sides = Vec::with_capacity(4);
    let mut push = |x: f32, y: f32, w: f32, h: f32, colour: Rgb| {
        if w > 0.0 && h > 0.0 {
            sides.push(Side {
                x,
                y,
                width: w,
                height: h,
                colour,
            });
        }
    };
    if let BorderSide::Solid { width: w, colour } = border.top {
        push(left, top, width, w.get(), colour);
    }
    if let BorderSide::Solid { width: w, colour } = border.bottom {
        push(left, top + height - w.get(), width, w.get(), colour);
    }
    if let BorderSide::Solid { width: w, colour } = border.left {
        push(left, top, w.get(), height, colour);
    }
    if let BorderSide::Solid { width: w, colour } = border.right {
        push(left + width - w.get(), top, w.get(), height, colour);
    }
    sides
}
