use crate::contracts::{ClassFrames, Error, Length, Page, PlacedRect, Warning};
use crate::layout::{BoxPaint, Ends, OutlineRecord, Window};

#[must_use = "a failed placement must be handled"]
pub(super) fn attach_outlines(
    decorations: &[BoxPaint],
    pages: &mut [Page],
    page_anchor: &[f32],
    pieces: &crate::contracts::PieceMap,
    frames: ClassFrames,
    warnings: &mut Vec<Warning>,
) -> Result<(), Error> {
    let mut lost = 0_usize;
    for paint in decorations {
        let record = match paint {
            BoxPaint::Outline(record) => record,
            BoxPaint::OutlineLost => {
                lost = lost.saturating_add(1);
                continue;
            }
            BoxPaint::Border(_)
            | BoxPaint::Fill(_)
            | BoxPaint::Shadow(_)
            | BoxPaint::ShadowLost(_) => continue,
        };
        if !record.has_ring() || !draw_across_pages(record, pages, page_anchor, pieces, frames)? {
            lost = lost.saturating_add(1);
        }
    }
    if lost > 0 {
        warnings.push(Warning::OutlineNotDrawn { count: lost });
    }
    Ok(())
}

fn draw_across_pages(
    record: &OutlineRecord,
    pages: &mut [Page],
    page_anchor: &[f32],
    pieces: &crate::contracts::PieceMap,
    frames: ClassFrames,
) -> Result<bool, Error> {
    let reached = reached_pages(record, pieces);
    let (Some(first), Some(last)) = (reached.iter().min().copied(), reached.iter().max().copied())
    else {
        return Ok(false);
    };
    let mut drew = false;
    for page in first..=last {
        let (Some(target), Some(anchor)) = (pages.get_mut(page), page_anchor.get(page).copied())
        else {
            continue;
        };
        let frame = frames.of_index(page);
        let top = frame.margin().top.get();
        let window = Window {
            top: anchor,
            floor: anchor + frame.usable_height().get(),
        };
        let ends = Ends {
            first: page == first,
            last: page == last,
        };
        for side in record.strips(window, ends) {
            drew = true;
            target.decorations.push(PlacedRect {
                x: Length::try_new(side.x, "an outline's x")?,
                y: Length::try_new(side.y - anchor + top, "placing an outline")?,
                width: Length::try_new(side.width, "an outline's width")?,
                height: Length::try_new(side.height, "an outline's height")?,
                colour: side.colour,
            });
        }
    }
    Ok(drew)
}

fn reached_pages(record: &OutlineRecord, pieces: &crate::contracts::PieceMap) -> Vec<usize> {
    let mut reached: Vec<usize> = Vec::new();
    for member in record.members() {
        for piece in pieces.pieces(*member) {
            if !reached.contains(&piece.page()) {
                reached.push(piece.page());
            }
        }
    }
    reached
}
