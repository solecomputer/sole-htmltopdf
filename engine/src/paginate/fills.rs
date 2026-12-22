use crate::contracts::{ClassFrames, Error, Length, Page, PlacedRect};

#[must_use = "a background that fails to place must be reported"]
pub(super) fn attach_fills(
    decorations: &[crate::layout::BoxPaint],
    pages: &mut [Page],
    page_anchor: &[f32],
    frames: ClassFrames,
) -> Result<(), Error> {
    let mut fills: Vec<(usize, &crate::layout::Backdrop)> = decorations
        .iter()
        .enumerate()
        .filter_map(|(index, paint)| match paint {
            crate::layout::BoxPaint::Fill(backdrop) => Some((index, backdrop)),
            crate::layout::BoxPaint::Border(_) => None,
        })
        .collect();
    fills.sort_by(|(index_a, a), (index_b, b)| {
        a.top()
            .get()
            .total_cmp(&b.top().get())
            .then_with(|| {
                (b.top().get() + b.height().get()).total_cmp(&(a.top().get() + a.height().get()))
            })
            .then_with(|| index_b.cmp(index_a))
    });
    for (_, fill) in fills {
        for (page, target) in pages.iter_mut().enumerate() {
            let Some(anchor) = page_anchor.get(page).copied() else {
                continue;
            };
            let frame = frames.of_index(page);
            push_fill(
                &mut target.backdrops,
                fill,
                PageWindow {
                    top: anchor,
                    next_top: page_anchor.get(page + 1).copied(),
                    frame_top: frame.margin().top.get(),
                    usable_height: frame.usable_height().get(),
                },
            )?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct PageWindow {
    top: f32,

    next_top: Option<f32>,

    frame_top: f32,

    usable_height: f32,
}

#[must_use = "a background piece that fails to place must be reported"]
fn push_fill(
    out: &mut Vec<PlacedRect>,
    fill: &crate::layout::Backdrop,
    window: PageWindow,
) -> Result<(), Error> {
    let box_top = fill.top().get();
    let box_bottom = box_top + fill.height().get();
    if window.next_top.is_some_and(|next| box_top >= next) {
        return Ok(());
    }
    let page_floor = window.top + window.usable_height;
    let piece_top = box_top.max(window.top);
    let piece_bottom = box_bottom.min(page_floor);
    if piece_bottom <= piece_top {
        return Ok(());
    }
    out.push(PlacedRect {
        x: fill.left(),
        y: Length::try_new(
            piece_top - window.top + window.frame_top,
            "a backdrop piece's top",
        )?,
        width: fill.width(),
        height: Length::try_new(piece_bottom - piece_top, "a backdrop piece's height")?,
        colour: fill.colour(),
    });
    Ok(())
}
