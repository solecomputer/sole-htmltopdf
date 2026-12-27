use crate::contracts::{BorderEdges, BoxOutline, Error, FlowUnits, Length};

use super::Decoration;
use super::blocks::{Extent, begins_at};
use super::contracts::{BoxPaint, OwnBorder, Sink};
use super::sides::Side;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Window {
    pub(crate) top: f32,
    pub(crate) floor: f32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Ends {
    pub(crate) first: bool,
    pub(crate) last: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OutlineRecord {
    frame: Decoration,
    outline: BoxOutline,
}

impl OutlineRecord {
    pub(crate) fn new(
        top: Option<Length>,
        bottom: Length,
        left: Length,
        width: Length,
        outline: BoxOutline,
        members: Vec<usize>,
        units: &FlowUnits,
    ) -> Result<Self, Error> {
        let frame = Decoration::new(
            top,
            bottom,
            left,
            width,
            BorderEdges::default(),
            members,
            units,
        )?;
        Ok(Self { frame, outline })
    }

    pub(crate) fn members(&self) -> &[usize] {
        self.frame.members()
    }

    pub(crate) fn rebased(
        self,
        offset: f32,
        members: &[usize],
        units: &FlowUnits,
    ) -> Result<Self, Error> {
        Ok(Self {
            frame: self.frame.rebased(offset, members, units)?,
            outline: self.outline,
        })
    }

    #[must_use]
    pub(crate) fn has_ring(&self) -> bool {
        let outward = self.outline.outward();
        self.frame.width().get() + 2.0 * outward > 0.0
            && self.frame.height().get() + 2.0 * outward > 0.0
    }

    #[must_use]
    pub(crate) fn strips(&self, window: Window, ends: Ends) -> Vec<Side> {
        if !self.has_ring() {
            return Vec::new();
        }
        let (left, width) = (self.frame.left().get(), self.frame.width().get());
        let box_top = self.frame.top().get();
        let box_bottom = box_top + self.frame.height().get();
        let piece_top = box_top.max(window.top);
        let piece_bottom = box_bottom.min(window.floor);
        if piece_bottom < piece_top {
            return Vec::new();
        }
        let (outward, thick) = (self.outline.outward(), self.outline.width());
        let reach = outward.max(0.0);
        let low = piece_top - if ends.first { reach } else { 0.0 };
        let high = piece_bottom + if ends.last { reach } else { 0.0 };
        let colour = self.outline.colour();
        let mut strips = Vec::with_capacity(4);
        let mut push = |x: f32, y: f32, w: f32, h: f32| {
            let (y0, y1) = (y.max(low), (y + h).min(high));
            if w > 0.0 && y1 > y0 {
                strips.push(Side {
                    x,
                    y: y0,
                    width: w,
                    height: y1 - y0,
                    colour,
                });
            }
        };
        let (ring_left, ring_width) = (left - outward, width + 2.0 * outward);
        if ends.first {
            push(ring_left, piece_top - outward, ring_width, thick);
        }
        if ends.last {
            push(ring_left, piece_bottom + outward - thick, ring_width, thick);
        }
        let side_top = if ends.first {
            piece_top - outward
        } else {
            piece_top
        };
        let side_bottom = if ends.last {
            piece_bottom + outward
        } else {
            piece_bottom
        };
        push(ring_left, side_top, thick, side_bottom - side_top);
        push(
            left + width + outward - thick,
            side_top,
            thick,
            side_bottom - side_top,
        );
        strips
    }
}

pub(super) fn record(
    outline: Option<BoxOutline>,
    sink: &mut Sink<'_>,
    own: OwnBorder,
    extent: Extent,
) -> Result<(), Error> {
    let Some(outline) = outline else {
        return Ok(());
    };

    if own == OwnBorder::CallerRecords {
        return Ok(());
    }
    let members: Vec<usize> = (extent.first_unit..sink.units.len()).collect();
    if members.is_empty() {
        sink.decorations.push(BoxPaint::OutlineLost);
        return Ok(());
    }
    let inside = sink
        .decorations
        .get(extent.first_record..)
        .unwrap_or_default();
    let top = extent
        .top
        .unwrap_or_else(|| begins_at(sink.units, &extent, inside));
    match OutlineRecord::new(
        Some(Length::try_new(top, "an outline's top")?),
        Length::try_new(extent.bottom, "an outline's bottom")?,
        Length::try_new(extent.left, "an outline's left")?,
        Length::try_new(extent.width, "an outline's width")?,
        outline,
        members,
        sink.units,
    ) {
        Ok(record) => sink.decorations.push(BoxPaint::Outline(record)),
        Err(Error::DecorationExtentDisagreesWithMembers { .. }) => {
            sink.decorations.push(BoxPaint::OutlineLost);
        }
        Err(other) => return Err(other),
    }
    Ok(())
}
