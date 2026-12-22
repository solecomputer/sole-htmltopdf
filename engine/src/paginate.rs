use crate::contracts::{
    BorderSide, ClassFrames, Error, FlowUnit, FragmentTree, Length, Page, PageSize, Pages,
    PlacedFragment, PlacedRect, Warning,
};
mod fills;
use self::fills::attach_fills;

pub(crate) const MAX_PAGES: usize = 100_000;

#[derive(Default)]
struct PlacedPage {
    bands: Vec<PlacedRect>,
    fragments: Vec<PlacedFragment>,
    images: Vec<crate::contracts::PlacedPicture>,
    vectors: Vec<crate::contracts::PlacedVector>,
    links: Vec<crate::contracts::PlacedLink>,
    anchors: Vec<crate::contracts::PlacedAnchor>,
}

fn place_page(
    units: Vec<FlowUnit>,
    page_top: f32,
    top: f32,
    usable_height: f32,
    carried: &mut Vec<PlacedRect>,
    carried_text: &mut Vec<PlacedFragment>,
    carried_links: &mut Vec<crate::contracts::PlacedLink>,
) -> Result<PlacedPage, Error> {
    let mut page = PlacedPage {
        bands: Vec::new(),
        fragments: Vec::new(),
        images: Vec::new(),
        vectors: Vec::new(),
        links: Vec::new(),
        anchors: Vec::new(),
    };

    resume_carried(carried, &mut page.bands, top, usable_height)?;
    resume_carried_links(carried_links, &mut page.links, top, usable_height)?;

    let band = crate::contracts::PageBand {
        top: Length::try_new(top, "a page band's top")?,
        height: Length::try_new(usable_height, "a page band's height")?,
    };
    for piece in std::mem::take(carried_text) {
        page.fragments.push(PlacedFragment {
            y: Length::try_new(top + piece.y.get(), "a continued glyph's baseline")?,
            clip: Some(band),
            ..piece
        });
    }
    for unit in units {
        let placed = PlacedUnit::place(unit, page_top, top)?;
        let (mut bands, mut fragments, mut images, mut vectors, mut links, mut anchors) =
            placed.into_parts();

        clip_to_page(&mut bands, carried, top + usable_height)?;
        clip_links_to_page(&mut links, carried_links, top, usable_height)?;
        bands.retain(|band| band.height.get() > 0.0);
        links.retain(|link| link.height.get() > 0.0);
        page.bands.append(&mut bands);
        page.fragments.append(&mut fragments);
        page.images.append(&mut images);
        page.vectors.append(&mut vectors);
        page.links.append(&mut links);
        page.anchors.append(&mut anchors);
    }
    carry_overflowing_glyphs(&mut page.fragments, carried_text, top, usable_height)?;
    Ok(page)
}

fn carry_overflowing_glyphs(
    fragments: &mut Vec<PlacedFragment>,
    carried_text: &mut Vec<PlacedFragment>,
    top: f32,
    usable_height: f32,
) -> Result<(), Error> {
    let floor = top + usable_height;
    let band = crate::contracts::PageBand {
        top: Length::try_new(top, "a page band's top")?,
        height: Length::try_new(usable_height, "a page band's height")?,
    };
    let mut kept = Vec::with_capacity(fragments.len());
    for mut fragment in std::mem::take(fragments) {
        let (above, below) = fragment.positioned.as_ref().map_or_else(
            || fragment.face.ink_extent(fragment.font_size.get()),
            |run| (run.ink_above, run.ink_below),
        );
        let ink_bottom = fragment.y.get() + below;

        if ink_bottom <= floor {
            kept.push(fragment);
            continue;
        }

        if fragment.y.get() - above >= floor {
            carried_text.push(PlacedFragment {
                y: Length::try_new(fragment.y.get() - floor, "a carried glyph's baseline")?,
                clip: Some(band),
                continued: false,
                ..fragment
            });
            continue;
        }

        let continuation = PlacedFragment {
            positioned: fragment.positioned.clone(),

            y: Length::try_new(fragment.y.get() - floor, "a continued glyph's baseline")?,
            clip: Some(band),
            continued: true,
            text: fragment.text.clone(),

            rules: fragment.rules.clone(),
            ..fragment
        };
        carried_text.push(continuation);
        fragment.clip = Some(band);
        kept.push(fragment);
    }
    *fragments = kept;
    Ok(())
}

fn attach_decorations(
    decorations: &[crate::layout::BoxPaint],
    pages: &mut [Page],
    page_anchor: &[f32],
    pieces: &crate::contracts::PieceMap,
    frames: ClassFrames,
    warnings: &mut Vec<Warning>,
) -> Result<(), Error> {
    attach_fills(decorations, pages, page_anchor, frames)?;

    let mut fragmented = 0_usize;

    let mut leaves_page = 0_usize;
    for paint in decorations {
        let crate::layout::BoxPaint::Border(decoration) = paint else {
            continue;
        };
        let mut home: Option<usize> = None;
        let mut spans = false;
        for member in decoration.members() {
            let Some(page) = pieces.sole_page(*member) else {
                spans = true;
                break;
            };
            match home {
                None => home = Some(page),
                Some(first) if first == page => {}
                Some(_) => {
                    spans = true;
                    break;
                }
            }
        }
        match (spans, home) {
            (false, Some(page))
                if fits_in(
                    decoration,
                    page_anchor.get(page).copied(),
                    frames.of_index(page).usable_height().get(),
                ) =>
            {
                if let (Some(target), Some(anchor)) =
                    (pages.get_mut(page), page_anchor.get(page).copied())
                {
                    let top = frames.of_index(page).margin().top.get();
                    push_sides(&mut target.decorations, decoration, anchor, top)?;
                }
            }

            (false, Some(_)) => leaves_page = leaves_page.saturating_add(1),

            (true, Some(_)) => {
                let mut reached: Vec<usize> = Vec::new();
                for member in decoration.members() {
                    for piece in pieces.pieces(*member) {
                        if !reached.contains(&piece.page()) {
                            reached.push(piece.page());
                        }
                    }
                }
                let (Some(first), Some(last)) =
                    (reached.iter().min().copied(), reached.iter().max().copied())
                else {
                    fragmented = fragmented.saturating_add(1);
                    continue;
                };
                for page in first..=last {
                    if let (Some(target), Some(anchor)) =
                        (pages.get_mut(page), page_anchor.get(page).copied())
                    {
                        let frame = frames.of_index(page);
                        push_fragment_sides(
                            &mut target.decorations,
                            decoration,
                            anchor,
                            frame.margin().top.get(),
                            frame.usable_height().get(),
                        )?;
                    }
                }
            }
            _ => fragmented = fragmented.saturating_add(1),
        }
    }
    if fragmented > 0 {
        warnings.push(Warning::BorderOnFragmentedBlock { count: fragmented });
    }
    if leaves_page > 0 {
        warnings.push(Warning::BorderLeavesItsPage { count: leaves_page });
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SideAction {
    Honour,

    Blank,

    NotChosen,
}

fn side_action(
    side: crate::contracts::PageSide,
    pages_placed: usize,
    progression: crate::contracts::Progression,
    more_follows: bool,
) -> SideAction {
    match (more_follows, side.lands_on(pages_placed, progression)) {
        (true, Some(true)) => SideAction::Honour,
        (true, Some(false)) => SideAction::Blank,
        (false, _) | (true, None) => SideAction::NotChosen,
    }
}

fn record_pieces(
    piece_map: &mut crate::contracts::PieceMap,
    first_unit: usize,
    count: usize,
    page_index: usize,
) {
    for offset in 0..count {
        piece_map.record(
            first_unit + offset,
            crate::contracts::PagePiece::reserving(page_index),
        );
    }
}

fn admit_page(
    pages: &mut Vec<Page>,
    page_anchor: &mut Vec<f32>,
    anchor: f32,
    page: PlacedPage,
    page_limit: usize,
) -> Result<(), Error> {
    if pages.len() >= page_limit {
        return Err(Error::PageLimitExceeded { limit: page_limit });
    }
    page_anchor.push(anchor);
    pages.push(finish_page(page));
    Ok(())
}

fn report_breaks(
    breaks: &crate::layout::Breaks,
    progression: crate::contracts::Progression,
    not_chosen: usize,
    warnings: &mut Vec<Warning>,
) {
    if breaks.ignored > 0 {
        warnings.push(Warning::PageBreakNotApplied {
            count: breaks.ignored,
        });
    }

    let first_side = usize::from(
        breaks
            .first_side
            .is_some_and(|side| side.lands_on(0, progression) != Some(true)),
    );
    let not_chosen = not_chosen
        .saturating_add(first_side)
        .saturating_add(breaks.unfollowed_sides);
    if not_chosen > 0 {
        warnings.push(Warning::PageSideNotChosen { count: not_chosen });
    }
    if breaks.superseded > 0 {
        warnings.push(Warning::SideBreakSuperseded {
            count: breaks.superseded,
        });
    }
}

fn report_layout_losses(
    not_enclosing: usize,
    on_rows: usize,
    trimmed: (usize, f32),
    unmeasured_baselines: usize,
    columns: crate::layout::ColumnLosses,
    warnings: &mut Vec<Warning>,
) {
    warnings.extend(columns.warnings());
    if trimmed.0 > 0 {
        warnings.push(Warning::LeadingTrimmedToFit {
            count: trimmed.0,
            points: trimmed.1,
        });
    }
    if not_enclosing > 0 {
        warnings.push(Warning::BorderDoesNotEncloseItsContent {
            count: not_enclosing,
        });
    }
    if on_rows > 0 {
        warnings.push(Warning::BorderOnRowOrRowGroup { count: on_rows });
    }
    if unmeasured_baselines > 0 {
        warnings.push(Warning::CellBaselineUnmeasured {
            count: unmeasured_baselines,
        });
    }
}

fn fits_in(
    decoration: &crate::layout::Decoration,
    anchor: Option<f32>,
    usable_height: f32,
) -> bool {
    anchor.is_some_and(|anchor| {
        let bottom = decoration.top().get() + decoration.height().get();
        decoration.top().get() >= anchor && bottom <= anchor + usable_height + EDGE_TOLERANCE
    })
}

const EDGE_TOLERANCE: f32 = 0.01;

fn push_sides(
    out: &mut Vec<PlacedRect>,
    decoration: &crate::layout::Decoration,
    page_top: f32,
    top: f32,
) -> Result<(), Error> {
    let local = |value: f32| Length::try_new(value - page_top + top, "placing a decoration");
    let border = decoration.border();
    let (left, width) = (decoration.left().get(), decoration.width().get());
    let (box_top, height) = (decoration.top().get(), decoration.height().get());

    let mut side = |x: f32, y: f32, w: f32, h: f32, colour| -> Result<(), Error> {
        if w <= 0.0 || h <= 0.0 {
            return Ok(());
        }
        out.push(PlacedRect {
            x: Length::try_new(x, "a decoration's x")?,
            y: local(y)?,
            width: Length::try_new(w, "a decoration's width")?,
            height: Length::try_new(h, "a decoration's height")?,
            colour,
        });
        Ok(())
    };

    if let BorderSide::Solid { width: w, colour } = border.top {
        side(left, box_top, width, w.get(), colour)?;
    }
    if let BorderSide::Solid { width: w, colour } = border.bottom {
        side(left, box_top + height - w.get(), width, w.get(), colour)?;
    }
    if let BorderSide::Solid { width: w, colour } = border.left {
        side(left, box_top, w.get(), height, colour)?;
    }
    if let BorderSide::Solid { width: w, colour } = border.right {
        side(left + width - w.get(), box_top, w.get(), height, colour)?;
    }
    Ok(())
}

fn push_fragment_sides(
    out: &mut Vec<PlacedRect>,
    decoration: &crate::layout::Decoration,
    page_top: f32,
    top: f32,
    usable_height: f32,
) -> Result<(), Error> {
    let local = |value: f32| Length::try_new(value - page_top + top, "placing a decoration piece");
    let border = decoration.border();
    let (left, width) = (decoration.left().get(), decoration.width().get());
    let (box_top, height) = (decoration.top().get(), decoration.height().get());
    let (box_bottom, page_floor) = (box_top + height, page_top + usable_height);

    let piece_top = box_top.max(page_top);
    let piece_bottom = box_bottom.min(page_floor);
    if piece_bottom <= piece_top {
        return Ok(());
    }

    let mut side = |x: f32, y: f32, w: f32, h: f32, colour| -> Result<(), Error> {
        if w <= 0.0 || h <= 0.0 {
            return Ok(());
        }
        out.push(PlacedRect {
            x: Length::try_new(x, "a decoration piece's x")?,
            y: local(y)?,
            width: Length::try_new(w, "a decoration piece's width")?,
            height: Length::try_new(h, "a decoration piece's height")?,
            colour,
        });
        Ok(())
    };

    if let BorderSide::Solid { width: w, colour } = border.top
        && box_top >= page_top
    {
        side(left, box_top, width, w.get(), colour)?;
    }
    if let BorderSide::Solid { width: w, colour } = border.bottom
        && box_bottom <= page_floor
    {
        side(left, box_bottom - w.get(), width, w.get(), colour)?;
    }
    let extent = piece_bottom - piece_top;
    if let BorderSide::Solid { width: w, colour } = border.left {
        side(left, piece_top, w.get(), extent, colour)?;
    }
    if let BorderSide::Solid { width: w, colour } = border.right {
        side(left + width - w.get(), piece_top, w.get(), extent, colour)?;
    }
    Ok(())
}

#[must_use = "pagination failures must be handled"]
pub(crate) fn paginate(
    tree: FragmentTree,
    progression: crate::contracts::Progression,
    page_size: PageSize,
    frames: ClassFrames,
    warnings: &mut Vec<Warning>,
) -> Result<Pages, Error> {
    let mut allowance =
        crate::contracts::Allowance::<crate::contracts::JobPages>::new(crate::contracts::MAX_PAGES);
    paginate_budgeted(
        tree,
        progression,
        page_size,
        frames,
        warnings,
        &mut allowance,
    )
}

#[must_use = "a shared page limit must be handled"]
pub(crate) fn paginate_budgeted(
    tree: FragmentTree,
    progression: crate::contracts::Progression,
    page_size: PageSize,
    frames: ClassFrames,
    warnings: &mut Vec<Warning>,
    allowance: &mut crate::contracts::Allowance<crate::contracts::JobPages>,
) -> Result<Pages, Error> {
    let room = allowance.remaining();
    if room == 0 {
        return Err(Error::PageLimitExceeded { limit: 0 });
    }
    let pages = paginate_bounded(tree, progression, page_size, frames, warnings, room)?;
    allowance.debit(pages.pages.len());
    Ok(pages)
}

fn units_that_fit(units: &[FlowUnit], page_bottom: f32, usable_height: f32) -> usize {
    let taken = units
        .iter()
        .take_while(|unit| unit.top().get() + unit.height().get() <= page_bottom + f32::EPSILON)
        .count();

    if taken == 0
        && let Some(unit) = units.first()
        && unit.height().get() > usable_height
    {
        return 1;
    }
    taken
}

type PlacedLanes = (
    Vec<crate::contracts::PlacedRect>,
    Vec<PlacedFragment>,
    Vec<crate::contracts::PlacedPicture>,
    Vec<crate::contracts::PlacedVector>,
    Vec<crate::contracts::PlacedLink>,
    Vec<crate::contracts::PlacedAnchor>,
);

fn finish_page(placed: PlacedPage) -> Page {
    Page {
        furniture: Vec::new(),
        fragments: placed.fragments,
        images: placed.images,
        vectors: placed.vectors,
        links: placed.links,
        anchors: placed.anchors,
        backdrops: Vec::new(),
        bands: placed.bands,
        decorations: Vec::new(),
    }
}

fn paginate_bounded(
    tree: FragmentTree,
    progression: crate::contracts::Progression,
    page_size: PageSize,
    frames: ClassFrames,
    warnings: &mut Vec<Warning>,
    page_limit: usize,
) -> Result<Pages, Error> {
    let shortest = frames.shortest();
    let content_height = tree.content_height.get();
    let canvas = tree.canvas;

    let box_top = FlowUnit::top;

    let mut piece_map = crate::contracts::PieceMap::for_units(tree.units.len());
    let mut next_unit = 0_usize;

    let mut remaining = tree.units;
    let mut forced = tree.breaks.points.iter().copied().peekable();
    let (keeps, split) = tree.breaks.keeps.honoured(shortest, &tree.breaks.points);
    warn_kept_blocks(&tree.breaks, frames, tree.limited, split, warnings);
    let mut not_chosen = 0_usize;
    let mut pages: Vec<Page> = Vec::new();

    let mut page_anchor: Vec<f32> = Vec::new();
    let mut page_top = 0.0_f32;

    let mut carried: Vec<PlacedRect> = Vec::new();

    let mut carried_text: Vec<PlacedFragment> = Vec::new();
    let mut carried_links: Vec<crate::contracts::PlacedLink> = Vec::new();

    loop {
        let frame = frames.of_index(pages.len());
        let top = frame.margin().top.get();
        let usable_height = frame.usable_height().get();
        let page_bottom = page_top + usable_height;

        let mut taken = units_that_fit(remaining.as_slice(), page_bottom, usable_height);

        let mut kept = None;
        if taken < remaining.as_slice().len() {
            let forced_at = forced.peek().map(|point| point.unit);
            let (cut, moved) = keeps.cut(&tree.breaks, next_unit, next_unit + taken, forced_at);
            taken = cut.saturating_sub(next_unit);
            kept = moved;
        }

        if let Some(point) = forced.peek() {
            taken = taken.min(point.unit.saturating_sub(next_unit));
        }

        let mine = remaining.take_first(taken);

        record_pieces(&mut piece_map, next_unit, mine.len(), pages.len());
        next_unit = next_unit.saturating_add(mine.len());

        let placed = place_page(
            mine,
            page_top,
            top,
            usable_height,
            &mut carried,
            &mut carried_text,
            &mut carried_links,
        )?;

        admit_page(&mut pages, &mut page_anchor, page_top, placed, page_limit)?;

        let reached = forced.next_if(|point| {
            point.unit <= next_unit && settled(&carried, &carried_text, &carried_links)
        });

        let sided = reached.and_then(|point| point.side.map(|side| (point, side)));
        if let Some((point, side)) = sided {
            match side_action(side, pages.len(), progression, !remaining.is_empty()) {
                SideAction::Honour => {}
                SideAction::Blank => {
                    let blank = PlacedPage::default();
                    admit_page(&mut pages, &mut page_anchor, point.top, blank, page_limit)?;
                }
                SideAction::NotChosen => not_chosen = not_chosen.saturating_add(1),
            }
        }

        let moved = kept.filter(|(first, _)| *first == next_unit);
        page_top = match (reached, remaining.as_slice().first()) {
            (Some(point), _) => point.top,
            _ if moved.is_some() => moved.map_or(page_bottom, |(_, top)| top.min(page_bottom)),
            (None, Some(next)) if box_top(next).get() < page_bottom => box_top(next).get(),
            (None, _) => page_bottom,
        };

        if settled(&carried, &carried_text, &carried_links)
            && page_top >= content_height
            && remaining.is_empty()
        {
            break;
        }
    }

    attach_decorations(
        &tree.decorations,
        &mut pages,
        &page_anchor,
        &piece_map,
        frames,
        warnings,
    )?;

    report_breaks(&tree.breaks, progression, not_chosen, warnings);

    report_layout_losses(
        tree.borders_not_enclosing,
        tree.borders_on_rows,
        tree.trimmed_leading,
        tree.unmeasured_baselines,
        tree.columns,
        warnings,
    );

    Ok(Pages {
        pages,
        page_size,
        canvas,
        frames,
    })
}

fn warn_kept_blocks(
    breaks: &crate::layout::Breaks,
    frames: ClassFrames,
    limited: crate::contracts::ShortestLimits,
    shortest_split: usize,
    warnings: &mut Vec<Warning>,
) {
    let (_, taller_than_every_page) = breaks.keeps.honoured(frames.tallest(), &breaks.points);
    if taller_than_every_page > 0 {
        warnings.push(Warning::KeptBlockSplit {
            count: taller_than_every_page,
        });
    }

    let shortest_only = shortest_split.saturating_sub(taller_than_every_page);
    warn_shortest_limit(frames, limited, shortest_only, warnings);
}

fn warn_shortest_limit(
    frames: ClassFrames,
    limited: crate::contracts::ShortestLimits,
    kept_blocks: usize,
    warnings: &mut Vec<Warning>,
) {
    let limits_applied = limited.rows > 0 || limited.pictures > 0 || kept_blocks > 0;
    if !limits_applied || frames.shortest().get() >= frames.tallest().get() {
        return;
    }
    warnings.push(Warning::ShortestPageLimited {
        rows_split: limited.rows,
        units_scaled: limited.pictures,
        keeps_split: kept_blocks,
        class: frames.shortest_class().label(),
    });
}

fn settled(
    surfaces: &[PlacedRect],
    glyphs: &[PlacedFragment],
    links: &[crate::contracts::PlacedLink],
) -> bool {
    surfaces.is_empty() && glyphs.is_empty() && links.is_empty()
}

fn resume_carried(
    carried: &mut Vec<PlacedRect>,
    bands: &mut Vec<PlacedRect>,
    top: f32,
    usable_height: f32,
) -> Result<(), Error> {
    for rect in std::mem::take(carried) {
        let offset = rect.y.get();

        if offset >= usable_height {
            carried.push(PlacedRect {
                y: Length::try_new(offset - usable_height, "a gap still to cross")?,
                ..rect
            });
            continue;
        }
        let room = (usable_height - offset).max(0.0);
        let height = rect.height.get().min(room);

        if height > 0.0 {
            bands.push(PlacedRect {
                y: Length::try_new(top + offset, "a carried band's top")?,
                height: Length::try_new(height, "a carried band's height")?,
                ..rect
            });
        }

        let left_over = rect.height.get() - height;
        if left_over > 0.0 {
            carried.push(PlacedRect {
                y: Length::try_new(0.0, "a band resuming at a page top")?,
                height: Length::try_new(left_over, "a band still to carry")?,
                ..rect
            });
        }
    }
    Ok(())
}

fn resume_carried_links(
    carried: &mut Vec<crate::contracts::PlacedLink>,
    links: &mut Vec<crate::contracts::PlacedLink>,
    top: f32,
    usable_height: f32,
) -> Result<(), Error> {
    for link in std::mem::take(carried) {
        let offset = link.y.get();
        if offset >= usable_height {
            carried.push(crate::contracts::PlacedLink {
                y: Length::try_new(offset - usable_height, "a link gap still to cross")?,
                ..link
            });
            continue;
        }
        let height = link.height.get().min(usable_height - offset);
        if height > 0.0 {
            links.push(crate::contracts::PlacedLink {
                y: Length::try_new(top + offset, "a carried link's top")?,
                height: Length::try_new(height, "a carried link's height")?,
                ..link.clone()
            });
        }
        let remaining = link.height.get() - height;
        if remaining > 0.0 {
            carried.push(crate::contracts::PlacedLink {
                y: Length::try_new(0.0, "a link resuming at a page top")?,
                height: Length::try_new(remaining, "a link still to carry")?,
                ..link
            });
        }
    }
    Ok(())
}

fn clip_to_page(
    bands: &mut [PlacedRect],
    carried: &mut Vec<PlacedRect>,
    page_floor: f32,
) -> Result<(), Error> {
    for band in bands {
        let bottom = band.y.get() + band.height.get();
        if bottom > page_floor {
            let clipped_at = band.y.get().max(page_floor);
            carried.push(PlacedRect {
                y: Length::try_new(clipped_at - page_floor, "a carried band's offset")?,
                height: Length::try_new(bottom - clipped_at, "a band's offcut")?,
                ..*band
            });
            let visible = (page_floor - band.y.get()).max(0.0);

            band.height = Length::try_new(visible, "a band clipped to its page")?;
        }
    }
    Ok(())
}

fn clip_links_to_page(
    links: &mut [crate::contracts::PlacedLink],
    carried: &mut Vec<crate::contracts::PlacedLink>,
    page_top: f32,
    usable_height: f32,
) -> Result<(), Error> {
    let floor = page_top + usable_height;
    for link in links {
        let bottom = link.y.get() + link.height.get();
        if bottom > floor {
            let clipped_at = link.y.get().max(floor);
            carried.push(crate::contracts::PlacedLink {
                y: Length::try_new(clipped_at - floor, "a carried link's offset")?,
                height: Length::try_new(bottom - clipped_at, "a link's remaining height")?,
                ..link.clone()
            });
        }
        let visible_top = link.y.get().max(page_top);
        let visible_bottom = bottom.min(floor);
        link.y = Length::try_new(visible_top, "a clipped link's top")?;
        link.height = Length::try_new(
            (visible_bottom - visible_top).max(0.0),
            "a clipped link's height",
        )?;
    }
    Ok(())
}

struct PlacedUnit {
    bands: Vec<crate::contracts::PlacedRect>,
    fragments: Vec<PlacedFragment>,
    images: Vec<crate::contracts::PlacedPicture>,
    vectors: Vec<crate::contracts::PlacedVector>,
    links: Vec<crate::contracts::PlacedLink>,
    anchors: Vec<crate::contracts::PlacedAnchor>,
}

impl PlacedUnit {
    fn place(unit: FlowUnit, page_top: f32, top: f32) -> Result<Self, Error> {
        let local = |y: f32| {
            Length::try_new(
                y - page_top + top,
                "converting a unit to page-local coordinates",
            )
        };

        match unit.kind() {
            crate::contracts::UnitKind::Line
            | crate::contracts::UnitKind::Row
            | crate::contracts::UnitKind::FlexLine
            | crate::contracts::UnitKind::RowSlice
            | crate::contracts::UnitKind::Image
            | crate::contracts::UnitKind::BoxAnchor => {}
        }
        let bands = place_bands(&unit, &local)?;

        let crate::contracts::UnitContents {
            fragments: unit_fragments,
            images: unit_images,
            vectors: unit_vectors,
            links: unit_links,
            marks: unit_marks,
        } = unit.into_contents();

        let vectors = place_vectors(unit_vectors, &local)?;
        let mut images = Vec::new();
        for image in unit_images {
            images.push(crate::contracts::PlacedPicture {
                asset: image.asset,
                x: image.x,
                y: local(image.y.get())?,
                width: image.width,
                height: image.height,
            });
        }
        let mut fragments = Vec::new();
        for fragment in unit_fragments {
            fragments.push(PlacedFragment {
                text: fragment.text,
                x: fragment.x,
                y: local(fragment.y.get())?,
                line_height: fragment.line_height,
                font_size: fragment.font_size,
                face: fragment.face,
                positioned: fragment.positioned,
                colour: fragment.colour,
                rules: fragment.rules,

                clip: None,
                continued: false,
            });
        }
        let mut links = Vec::new();
        for link in unit_links {
            links.push(crate::contracts::PlacedLink {
                target: link.target,
                x: link.x,
                y: local(link.y.get())?,
                width: link.width,
                height: link.height,
            });
        }

        let mut anchors = Vec::new();
        for mark in unit_marks {
            anchors.push(crate::contracts::PlacedAnchor {
                anchor: mark.anchor,
                x: mark.x,
                y: local(mark.y.get())?,
            });
        }
        Ok(Self {
            bands,
            fragments,
            images,
            vectors,
            links,
            anchors,
        })
    }

    fn into_parts(self) -> PlacedLanes {
        (
            self.bands,
            self.fragments,
            self.images,
            self.vectors,
            self.links,
            self.anchors,
        )
    }
}

fn place_bands(
    unit: &FlowUnit,
    local: &impl Fn(f32) -> Result<Length, Error>,
) -> Result<Vec<crate::contracts::PlacedRect>, Error> {
    let mut bands = Vec::new();
    for nested in unit.nested() {
        bands.push(crate::contracts::PlacedRect {
            x: nested.left,
            y: local(nested.top.get())?,
            width: nested.width,
            height: nested.height,
            colour: nested.colour,
        });
    }
    let own = match unit.band() {
        crate::contracts::Band::Canvas => None,
        crate::contracts::Band::Painted {
            colour,
            left,
            width,
        } => Some(crate::contracts::PlacedRect {
            x: left,
            y: local(unit.top().get())?,
            width,
            height: unit.height(),
            colour,
        }),
    };

    if let Some(own) = own {
        bands.insert(0, own);
    }
    Ok(bands)
}

fn place_vectors(
    vectors: Vec<crate::contracts::FlowVector>,
    local: &impl Fn(f32) -> Result<Length, Error>,
) -> Result<Vec<crate::contracts::PlacedVector>, Error> {
    let mut placed = Vec::with_capacity(vectors.len());
    for vector in vectors {
        placed.push(crate::contracts::PlacedVector {
            graphic: vector.graphic,
            x: vector.x,
            y: local(vector.y.get())?,
            width: vector.width,
            height: vector.height,
        });
    }
    Ok(placed)
}
