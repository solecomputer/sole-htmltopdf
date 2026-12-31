use crate::contracts::{
    ClassFrames, Error, Length, Opacity, Page, PlacedFill, PlacedRect, PlacedShadow, Warning,
};
use crate::layout::{BoxPaint, ShadowRecord, layers};

const MOST_LAYERS_IN_A_DOCUMENT: usize = 20_000;

#[derive(Clone, Copy)]
struct Window {
    top: f32,
    floor: f32,
    next_top: Option<f32>,
    frame_top: f32,
}

#[must_use = "a failed placement must be handled"]
pub(super) fn attach_shadows(
    decorations: &[BoxPaint],
    pages: &mut [Page],
    page_anchor: &[f32],
    frames: ClassFrames,
    warnings: &mut Vec<Warning>,
) -> Result<(), Error> {
    let mut lost = 0_usize;
    let mut records: Vec<(usize, &ShadowRecord)> = Vec::new();
    for (index, paint) in decorations.iter().enumerate() {
        match paint {
            BoxPaint::Shadow(record) => records.push((index, record)),
            BoxPaint::ShadowLost(count) => lost = lost.saturating_add(*count),
            BoxPaint::Border(_)
            | BoxPaint::Fill(_)
            | BoxPaint::Outline(_)
            | BoxPaint::OutlineLost => {}
        }
    }

    records.sort_by(|(index_a, a), (index_b, b)| {
        a.top()
            .total_cmp(&b.top())
            .then_with(|| b.bottom().total_cmp(&a.bottom()))
            .then_with(|| index_b.cmp(index_a))
    });
    let mut used_layers = 0_usize;
    for (_, record) in records {
        let windows = windows_of(record, pages.len(), page_anchor, frames);
        if windows.is_empty() {
            lost = lost.saturating_add(record.shadows().len());
            continue;
        }

        let mut placed: Vec<(usize, PlacedShadow)> = Vec::new();
        for (page, window) in windows {
            for shadow in record.shadows().iter().rev() {
                if let Some(drawn) = place(record, shadow, window)? {
                    placed.push((page, drawn));
                }
            }
        }

        let cost = placed
            .iter()
            .map(|(_, drawn)| drawn.layers.len())
            .fold(0, usize::saturating_add);
        if used_layers.saturating_add(cost) > MOST_LAYERS_IN_A_DOCUMENT {
            lost = lost.saturating_add(record.shadows().len());
            continue;
        }
        used_layers = used_layers.saturating_add(cost);
        for (page, drawn) in placed {
            if let Some(target) = pages.get_mut(page) {
                target.shadows.push(drawn);
            }
        }
    }
    if lost > 0 {
        warnings.push(Warning::BoxShadowNotDrawn { count: lost });
    }
    Ok(())
}

fn windows_of(
    record: &ShadowRecord,
    page_count: usize,
    page_anchor: &[f32],
    frames: ClassFrames,
) -> Vec<(usize, Window)> {
    (0..page_count)
        .filter_map(|page| {
            let anchor = page_anchor.get(page).copied()?;
            let frame = frames.of_index(page);
            let window = Window {
                top: anchor,
                floor: anchor + frame.usable_height().get(),
                next_top: page_anchor.get(page + 1).copied(),
                frame_top: frame.margin().top.get(),
            };
            holds(record, window).then_some((page, window))
        })
        .collect()
}

fn holds(record: &ShadowRecord, window: Window) -> bool {
    let (top, bottom) = (record.top(), record.bottom());
    !(window.next_top.is_some_and(|next| top >= next)
        || window.floor <= top
        || bottom <= window.top
        || bottom.min(window.floor) <= top.max(window.top))
}

fn place(
    record: &ShadowRecord,
    shadow: &crate::contracts::UsedShadow,
    window: Window,
) -> Result<Option<PlacedShadow>, Error> {
    let (top, bottom) = (record.top(), record.bottom());
    if !holds(record, window) {
        return Ok(None);
    }
    let continues_up = top < window.top;

    let continues_down = bottom > window.floor || window.next_top.is_some_and(|next| bottom > next);
    let piece_top = top.max(window.top);
    let piece_bottom = bottom.min(window.floor);

    let radii = record
        .rounded()
        .filter(|round| round.sits_in(window.top, window.next_top, window.floor))
        .map(|round| round.radii());
    let colour = shadow.ink;
    let (left, width) = (record.left(), record.width());
    let fill = |grow: f32,
                radii: Option<crate::contracts::UsedRadii>|
     -> Result<Option<PlacedFill>, Error> {
        let (x, w) = (left + shadow.dx - grow, width + 2.0 * grow);

        let y0 = if continues_up {
            piece_top
        } else {
            top + shadow.dy - grow
        };
        let y1 = if continues_down {
            piece_bottom
        } else {
            bottom + shadow.dy + grow
        };
        if w <= 0.0 || y1 <= y0 {
            return Ok(None);
        }
        let radii = if continues_up || continues_down {
            None
        } else {
            radii.and_then(|radii| radii.grown(grow))
        };
        Ok(Some(PlacedFill {
            radial: None,
            rect: PlacedRect {
                x: Length::try_new(x, "a shadow's x")?,
                y: Length::try_new(y0 - window.top + window.frame_top, "a shadow's y")?,
                width: Length::try_new(w, "a shadow's width")?,
                height: Length::try_new(y1 - y0, "a shadow's height")?,
                colour,
            },
            radii,
        }))
    };

    let hole = PlacedFill {
        radial: None,
        rect: PlacedRect {
            x: Length::try_new(left, "a shadow hole's x")?,
            y: Length::try_new(
                piece_top - window.top + window.frame_top,
                "a shadow hole's y",
            )?,
            width: Length::try_new(width, "a shadow hole's width")?,
            height: Length::try_new(piece_bottom - piece_top, "a shadow hole's height")?,
            colour,
        },
        radii: if continues_up || continues_down {
            None
        } else {
            radii
        },
    };
    let mut placed = Vec::new();
    for layer in layers(shadow) {
        if let Some(shape) = fill(layer.grow, radii)? {
            placed.push((shape, Opacity::try_new(layer.strength)?));
        }
    }
    Ok((!placed.is_empty()).then_some(PlacedShadow {
        hole,
        layers: placed,
    }))
}
