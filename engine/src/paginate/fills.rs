use crate::contracts::{ClassFrames, Error, Length, Page, PlacedRect};

#[must_use = "a background that fails to place must be reported"]
pub(super) fn attach_fills(
    decorations: &[crate::layout::BoxPaint],
    pages: &mut [Page],
    page_anchor: &[f32],
    frames: ClassFrames,
    rounded: &mut std::collections::BTreeSet<usize>,
) -> Result<(), Error> {
    let mut fills: Vec<(usize, &crate::layout::Backdrop)> = decorations
        .iter()
        .enumerate()
        .filter_map(|(index, paint)| match paint {
            crate::layout::BoxPaint::Fill(backdrop) => Some((index, backdrop)),
            crate::layout::BoxPaint::Border(_)
            | crate::layout::BoxPaint::Outline(_)
            | crate::layout::BoxPaint::OutlineLost
            | crate::layout::BoxPaint::Shadow(_)
            | crate::layout::BoxPaint::ShadowLost(_) => None,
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
                rounded,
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
    out: &mut Vec<crate::contracts::PlacedFill>,
    fill: &crate::layout::Backdrop,
    window: PageWindow,
    rounded: &mut std::collections::BTreeSet<usize>,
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

    let radii = fill
        .rounded()
        .filter(|round| round.sits_in(window.top, window.next_top, page_floor))
        .map(|round| {
            rounded.insert(round.id());
            round.radii()
        });
    let (colour, radial) = match fill.paint() {
        crate::layout::FillPaint::Solid(colour) => (colour, None),
        crate::layout::FillPaint::Radial(image, border) => {
            if fill.width().get() <= border.horizontal() || fill.height().get() <= border.vertical()
            {
                return Ok(());
            }
            let position = crate::contracts::PlacedRadial {
                image,
                x: Length::try_new(border.left.used_width(), "gradient left inset")?,
                y: Length::try_new(
                    box_top - piece_top + border.top.used_width(),
                    "gradient top inset",
                )?,
                width: Length::try_new(
                    (fill.width().get() - border.horizontal()).max(0.0),
                    "gradient width",
                )?,
                height: Length::try_new(
                    (fill.height().get() - border.vertical()).max(0.0),
                    "gradient height",
                )?,
            };
            (image.end, Some(position))
        }
    };
    out.push(crate::contracts::PlacedFill {
        radial,
        rect: PlacedRect {
            x: fill.left(),
            y: Length::try_new(
                piece_top - window.top + window.frame_top,
                "a backdrop piece's top",
            )?,
            width: fill.width(),
            height: Length::try_new(piece_bottom - piece_top, "a backdrop piece's height")?,
            colour,
        },
        radii,
    });
    Ok(())
}

#[must_use = "a ring that fails to place must be reported"]
pub(super) fn push_ring(
    out: &mut Vec<crate::contracts::PlacedRing>,
    decoration: &crate::layout::Decoration,
    round: crate::layout::RoundedBox,
    page_top: f32,
    frame_top: f32,
    after: usize,
) -> Result<bool, Error> {
    let crate::contracts::BorderSide::Solid { width, colour } = decoration.border().top else {
        return Ok(false);
    };
    out.push(crate::contracts::PlacedRing {
        after,
        rect: PlacedRect {
            x: decoration.left(),
            y: Length::try_new(
                decoration.top().get() - page_top + frame_top,
                "a ring's top",
            )?,
            width: decoration.width(),
            height: decoration.height(),
            colour,
        },
        radii: round.radii(),
        width,
    });
    Ok(true)
}

#[must_use = "a ring that fails to place must be reported"]
pub(super) fn place_ring(
    out: &mut Vec<crate::contracts::PlacedRing>,
    decoration: &crate::layout::Decoration,
    window: (f32, Option<f32>, f32),
    frame_top: f32,
    after: usize,
) -> Result<Option<usize>, Error> {
    let (anchor, next, floor) = window;
    let Some(round) = decoration
        .rounded()
        .filter(|round| round.sits_in(anchor, next, floor))
    else {
        return Ok(None);
    };
    Ok(push_ring(out, decoration, round, anchor, frame_top, after)?.then_some(round.id()))
}

pub(super) fn square_warning(declared: usize, drawn: usize) -> Option<crate::contracts::Warning> {
    let count = declared.saturating_sub(drawn);
    (count > 0).then_some(crate::contracts::Warning::BorderRadiusNotDrawn { count })
}
