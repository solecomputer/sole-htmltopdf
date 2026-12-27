use crate::contracts::{
    DocumentFacts, Edge, Error, Furniture, Length, MarginBand, PageFacts, PageFrame, Pages,
    PlacedFurniture,
};

struct Ink {
    top: f32,
    bottom: f32,
    left: f32,
    right: f32,
}

impl Ink {
    fn shares_space_with(&self, other: &Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

pub(crate) struct Refusal {
    band: &'static str,
    axis: crate::contracts::Axis,
    needed: f32,
    available: f32,
    count: usize,
    first_page: usize,
}

pub(crate) struct Templating<'a> {
    pub(crate) document: &'a DocumentFacts,
    pub(crate) bindings: &'a [(String, String)],
    pub(crate) span: &'a crate::contracts::DocumentSpan,
    pub(crate) notices: crate::contracts::TemplateNotices,
}

pub(crate) fn stamp(
    pages: &mut Pages,
    dressings: &PageDressings,
    subdocuments: &crate::contracts::Subdocuments,
    usable: crate::contracts::UsableHeight,
    templating: &Templating<'_>,
    warnings: &mut Vec<crate::contracts::Warning>,
) -> Result<(), Error> {
    let &Templating {
        document,
        bindings,
        span,
        notices,
    } = templating;

    if dressings.is_empty() {
        return Ok(());
    }
    if notices == crate::contracts::TemplateNotices::All {
        for (_, dressing) in dressings.distinct() {
            let mut found = Vec::new();
            complete_notices(&dressing.furniture, subdocuments, templating, &mut found);
            for warning in found {
                push_once(warnings, warning);
            }
        }
    }

    let total = pages.pages.len();

    let mut pages_with_overlap = 0_usize;
    let mut refusals: Vec<Refusal> = Vec::new();

    let mut beyond = BorderTally::default();
    let mut lost = BorderTally::default();
    for index in 0..total {
        let dressing = dressings.for_index(index);

        let facts =
            PageFacts::of_span(pages, span, index, document).ok_or(Error::InvalidPageSpan)?;
        let mut placed = Vec::new();

        let mut under = Vec::new();
        let mut page_beyond = BorderTally::default();
        let mut page_lost = BorderTally::default();
        let overlaps = place_page_bands(
            dressing,
            subdocuments,
            (usable, &facts, bindings),
            &mut Placement {
                out: &mut placed,
                under: &mut under,
                beyond: &mut page_beyond,
                lost: &mut page_lost,
            },
            &mut refusals,
            warnings,
        )?;
        beyond = beyond.most(page_beyond);
        lost = lost.most(page_lost);
        if let Some(page) = pages.pages.get_mut(index) {
            under.extend(placed);
            page.furniture = under;
        }
        if overlaps > 0 {
            pages_with_overlap = pages_with_overlap.saturating_add(1);
        }
    }
    report_refusals(refusals, warnings);
    report_borders(beyond, "borders beyond the band", warnings);
    report_borders(lost, "borders", warnings);

    for (_, dressing) in dressings.distinct() {
        let sharing = dressings.classes_sharing(dressing);
        let (furniture, frame) = (&dressing.furniture, &dressing.frame);

        for (band, rect, edge) in [
            (
                furniture.top.as_ref(),
                &frame.header,
                band_name(Edge::Top, &sharing),
            ),
            (
                furniture.bottom.as_ref(),
                &frame.footer,
                band_name(Edge::Bottom, &sharing),
            ),
        ] {
            if let Some(band) = band
                && !fits(band, rect)
            {
                push_once(
                    warnings,
                    crate::contracts::Warning::FurnitureRefused {
                        edge,
                        needed: ink_height(band),
                        available: rect.height.get(),
                    },
                );
            }
        }

        for name in unsupplied_facts(furniture, subdocuments, templating, document) {
            push_once(
                warnings,
                crate::contracts::Warning::FurnitureFactMissing { name },
            );
        }
    }
    if pages_with_overlap > 0 {
        warnings.push(crate::contracts::Warning::FurnitureSlotsOverlap {
            count: pages_with_overlap,
        });
    }
    Ok(())
}

fn ink_height(band: &MarginBand) -> f32 {
    let (ascent, descent) = band.face.vertical();
    let size = band.font_size.get();
    (f32::from(ascent) + f32::from(descent)) / 1000.0 * size
}

fn report_refusals(refusals: Vec<Refusal>, warnings: &mut Vec<crate::contracts::Warning>) {
    for refusal in refusals {
        let remedy = match refusal.axis {
            crate::contracts::Axis::Vertical => {
                "its text is not drawn, so raise the page margin on that edge or shorten the markup"
            }

            crate::contracts::Axis::Horizontal => {
                "its text is not drawn, so widen the page, reduce the side margins, \
                 or break the markup so it can wrap"
            }
        };
        warnings.push(crate::contracts::Warning::FurnitureTooBig {
            band: refusal.band,
            axis: refusal.axis,
            needed: refusal.needed,
            available: refusal.available,
            count: refusal.count,
            first_page: refusal.first_page,
            remedy,
        });
    }
}

fn fits(band: &MarginBand, rect: &crate::contracts::FrameRect) -> bool {
    ink_height(band) <= rect.height.get()
}

struct BandContext<'a> {
    rect: &'a crate::contracts::FrameRect,
    edge: Edge,
    usable: crate::contracts::UsableHeight,
    facts: &'a PageFacts,
    bindings: &'a [(String, String)],

    rule_clearance: f32,
}

impl BandContext<'_> {
    fn bottom_clearance(&self) -> f32 {
        match self.edge {
            Edge::Top => self.rule_clearance,
            Edge::Bottom => 0.0,
        }
    }

    fn raise_for(&self, ink_top: f32, ink_bottom: f32) -> (f32, Option<f32>) {
        if ink_top > ink_bottom {
            return (0.0, None);
        }
        let height = self.rect.height.get();
        match vertical_fit_clear(ink_top, ink_bottom, height, self.bottom_clearance()) {
            VerticalFit::Raised(raise) => (raise, None),
            VerticalFit::TooTall(needed) => (0.0, Some(needed)),
        }
    }
}

const RULE_GAP_EM: f32 = 0.15;

fn rule_clearance(band: &MarginBand) -> f32 {
    band.rule.map_or(0.0, |rule| {
        rule.thickness.get() + RULE_GAP_EM * band.font_size.get()
    })
}

struct Placement<'a> {
    out: &'a mut Vec<PlacedFurniture>,
    under: &'a mut Vec<PlacedFurniture>,
    beyond: &'a mut BorderTally,
    lost: &'a mut BorderTally,
}

fn place_page_bands(
    dressing: &Dressing,
    subdocuments: &crate::contracts::Subdocuments,
    (usable, facts, bindings): (
        crate::contracts::UsableHeight,
        &PageFacts,
        &[(String, String)],
    ),
    placement: &mut Placement<'_>,
    refusals: &mut Vec<Refusal>,
    warnings: &mut Vec<crate::contracts::Warning>,
) -> Result<usize, Error> {
    let (furniture, frame) = (&dressing.furniture, &dressing.frame);
    let mut overlaps = 0_usize;
    for (band, rect, edge) in [
        (furniture.top.as_ref(), &frame.header, Edge::Top),
        (furniture.bottom.as_ref(), &frame.footer, Edge::Bottom),
    ] {
        if let Some(band) = band.filter(|band| fits(band, rect)) {
            place(
                band,
                subdocuments,
                &BandContext {
                    rect,
                    edge,
                    usable,
                    facts,
                    bindings,
                    rule_clearance: rule_clearance(band),
                },
                placement,
                &mut overlaps,
                refusals,
                warnings,
            )?;
        }
    }
    Ok(overlaps)
}

fn report_borders(
    tally: BorderTally,
    kind: &'static str,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    for (band, count) in [("top", tally.top), ("bottom", tally.bottom)] {
        if count > 0 {
            warnings.push(crate::contracts::Warning::FurnitureInkNotDrawn { band, kind, count });
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct BorderTally {
    top: usize,
    bottom: usize,
}

impl BorderTally {
    fn most(self, other: Self) -> Self {
        Self {
            top: self.top.max(other.top),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn add(&mut self, edge: Edge, count: usize) {
        match edge {
            Edge::Top => self.top = self.top.saturating_add(count),
            Edge::Bottom => self.bottom = self.bottom.saturating_add(count),
        }
    }
}

const EDGE_TOLERANCE: f32 = 0.01;

fn place(
    band: &MarginBand,
    subdocuments: &crate::contracts::Subdocuments,
    context: &BandContext<'_>,
    placement: &mut Placement<'_>,
    overlaps: &mut usize,
    refusals: &mut Vec<Refusal>,
    warnings: &mut Vec<crate::contracts::Warning>,
) -> Result<(), Error> {
    let &BandContext {
        rect, edge, facts, ..
    } = context;
    let size = band.font_size.get();
    let line_height = size * 1.2;

    let hugging = rect.baseline_for(edge, band.placement, band.face, size, line_height);

    let slack = (rect.height.get() - ink_height(band)).max(0.0);
    let away = context.rule_clearance.min(slack);
    let baseline = match (edge, band.placement) {
        (Edge::Top, crate::contracts::VerticalPlacement::InnerEdge) => hugging - away,
        (Edge::Bottom, crate::contracts::VerticalPlacement::InnerEdge) => hugging + away,
        (_, crate::contracts::VerticalPlacement::Centred) => hugging,
    };

    if let Some(rule) = band.rule {
        let y = match edge {
            Edge::Top => rect.y.get() + rect.height.get() - rule.thickness.get(),
            Edge::Bottom => rect.y.get(),
        };
        placement.out.push(PlacedFurniture::Rule {
            x: rect.x,
            y: Length::try_new(y, "a furniture rule's top edge")?,
            width: rect.width,
            height: rule.thickness,
            colour: rule.colour,
        });
    }

    let mut spans: Vec<Ink> = Vec::new();

    for (which, content) in band.content.iter().enumerate() {
        let slot = match content {
            crate::contracts::BoxContent::Slot(slot) => slot,
            crate::contracts::BoxContent::Document(id) => {
                place_subdocument(
                    *id,
                    subdocuments,
                    context,
                    placement,
                    &mut spans,
                    refusals,
                    warnings,
                )?;
                continue;
            }
        };
        let text = slot.stamp(facts);
        if text.is_empty() {
            continue;
        }
        let width = crate::reader_text::measure(band.face, &text, size);
        let left = rect.x.get();
        let x = match which {
            0 => left,
            1 => left + (rect.width.get() - width) / 2.0,
            _ => left + rect.width.get() - width,
        };
        spans.push(Ink {
            top: baseline - size,
            bottom: baseline,
            left: x,
            right: x + width,
        });
        placement.out.push(PlacedFurniture::Text {
            text,
            x: Length::try_new(x, "a furniture slot's left edge")?,
            baseline: Length::try_new(baseline, "a furniture slot's baseline")?,
            font_size: band.font_size,
            face: band.face,
            positioned: None,
            colour: band.colour,

            tracking: crate::contracts::Tracking::NONE,
        });
    }

    for (index, first) in spans.iter().enumerate() {
        for second in spans.iter().skip(index + 1) {
            if first.shares_space_with(second) {
                *overlaps = overlaps.saturating_add(1);
            }
        }
    }

    Ok(())
}

fn unsupplied_facts(
    furniture: &Furniture,
    subdocuments: &crate::contracts::Subdocuments,
    templating: &Templating<'_>,
    document: &DocumentFacts,
) -> Vec<&'static str> {
    let mut unsupplied: Vec<&'static str> = Vec::new();
    for band in [furniture.top.as_ref(), furniture.bottom.as_ref()]
        .into_iter()
        .flatten()
    {
        let from_bands: Vec<crate::contracts::PageToken> = band
            .content
            .iter()
            .flat_map(|content| match content {
                crate::contracts::BoxContent::Slot(slot) => slot.tokens().cloned().collect(),
                crate::contracts::BoxContent::Document(id) => subdocuments
                    .get(*id)
                    .map(|tree| {
                        let mut found = Vec::new();
                        collect_tokens(&tree.root, templating.bindings, document, &mut found);
                        found
                    })
                    .unwrap_or_default(),
            })
            .collect();
        for token in &from_bands {
            use crate::contracts::PageToken as Token;
            let missing = match *token {
                Token::Title if document.title.is_none() => "the document title",
                Token::Source
                    if document.source.is_none()
                        && templating.notices == crate::contracts::TemplateNotices::Primary =>
                {
                    "the input's name"
                }
                Token::Date if document.date.is_none() => "[date]",
                Token::Time if document.time.is_none() => "[time]",

                Token::Title
                | Token::Source
                | Token::Date
                | Token::Time
                | Token::Page
                | Token::Pages
                | Token::Unanswerable(_)
                | Token::Replaced(_) => continue,
            };
            if !unsupplied.contains(&missing) {
                unsupplied.push(missing);
            }
        }
    }
    unsupplied
}

fn complete_notices(
    furniture: &Furniture,
    subdocuments: &crate::contracts::Subdocuments,
    templating: &Templating<'_>,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    for (band, named) in [
        (furniture.top.as_ref(), "top"),
        (furniture.bottom.as_ref(), "bottom"),
    ] {
        let Some(band) = band else { continue };
        for content in &band.content {
            match content {
                crate::contracts::BoxContent::Slot(slot) => {
                    for token in slot.tokens() {
                        match token {
                            crate::contracts::PageToken::Unanswerable(name) => {
                                let _ = report_resolution(name, named, templating, warnings);
                            }
                            crate::contracts::PageToken::Source => {
                                let _ = report_resolution("webpage", named, templating, warnings);
                            }
                            crate::contracts::PageToken::Page
                            | crate::contracts::PageToken::Pages
                            | crate::contracts::PageToken::Title
                            | crate::contracts::PageToken::Date
                            | crate::contracts::PageToken::Time
                            | crate::contracts::PageToken::Replaced(_) => {}
                        }
                    }
                }
                crate::contracts::BoxContent::Document(id) => {
                    if let Some(tree) = subdocuments.get(*id) {
                        complete_tree_notices(&tree.root, named, templating, warnings);
                    }
                }
            }
        }
    }
}

fn complete_tree_notices(
    node: &crate::contracts::BoxNode,
    band: &'static str,
    templating: &Templating<'_>,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    if let crate::contracts::InlineContent::Text(text) = &node.content {
        let _ = crate::contracts::parse_template(text, |name| {
            report_resolution(name, band, templating, warnings)
        });
    }
    for child in &node.children {
        complete_tree_notices(child, band, templating, warnings);
    }
}

#[must_use]
fn report_resolution(
    name: &str,
    band: &'static str,
    templating: &Templating<'_>,
    warnings: &mut Vec<crate::contracts::Warning>,
) -> Option<crate::contracts::PageToken> {
    let named = templating.document.source.is_some();
    let (token, primary) = crate::contracts::resolve_token(name, templating.bindings, named)?;
    let underlying = crate::contracts::builtin_token(name, named).and_then(|(_, notice)| notice);
    for notice in [primary, underlying].into_iter().flatten() {
        let raised = crate::contracts::Warning::FurnitureTemplate { band, notice };
        if !warnings.contains(&raised) {
            warnings.push(raised);
        }
    }
    Some(token)
}

fn collect_tokens(
    node: &crate::contracts::BoxNode,
    bindings: &[(String, String)],
    document: &DocumentFacts,
    found: &mut Vec<crate::contracts::PageToken>,
) {
    if let crate::contracts::InlineContent::Text(text) = &node.content {
        let named = document.source.is_some();
        let slot = crate::contracts::parse_template(text, |name| {
            crate::contracts::resolve_token(name, bindings, named).map(|(token, _)| token)
        });
        found.extend(slot.tokens().cloned());
    }
    for child in &node.children {
        collect_tokens(child, bindings, document, found);
    }
}

fn stamp_tree(
    node: &mut crate::contracts::BoxNode,
    facts: &PageFacts,
    bindings: &[(String, String)],
    band: &'static str,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    if let crate::contracts::InlineContent::Text(text) = &node.content {
        let named = facts.has_named_source();
        let slot = crate::contracts::parse_template(text, |name| {
            let (token, notice) = crate::contracts::resolve_token(name, bindings, named)?;
            if let Some(notice) = notice {
                let raised = crate::contracts::Warning::FurnitureTemplate { band, notice };
                if !warnings.contains(&raised) {
                    warnings.push(raised);
                }
            }
            Some(token)
        });
        node.content = crate::contracts::InlineContent::Text(slot.stamp(facts));
    }
    for child in &mut node.children {
        stamp_tree(child, facts, bindings, band, warnings);
    }
}

fn place_borders(
    column: &crate::contracts::FragmentTree,
    rect: &crate::contracts::FrameRect,
    edge: Edge,
    raise: f32,
    placement: &mut Placement<'_>,
) {
    placement.lost.add(
        edge,
        column
            .borders_on_rows
            .saturating_add(column.borders_not_enclosing)
            .saturating_add(column.columns.borders),
    );
    for paint in &column.decorations {
        let decoration = match paint {
            crate::layout::BoxPaint::Border(decoration) => decoration,

            crate::layout::BoxPaint::Fill(_)
            | crate::layout::BoxPaint::Outline(_)
            | crate::layout::BoxPaint::OutlineLost
            | crate::layout::BoxPaint::Shadow(_)
            | crate::layout::BoxPaint::ShadowLost(_) => continue,
        };
        let sides = crate::layout::sides_of(decoration);
        let inside = sides.iter().all(|side| {
            side.x >= -EDGE_TOLERANCE
                && side.x + side.width <= rect.width.get() + EDGE_TOLERANCE
                && side.y - raise >= -EDGE_TOLERANCE
                && side.y - raise + side.height <= rect.height.get() + EDGE_TOLERANCE
        });
        if !inside {
            placement.beyond.add(edge, 1);
            continue;
        }
        placement
            .under
            .extend(sides.iter().map(|side| PlacedFurniture::Rule {
                x: crate::contracts::Length::from_finite(rect.x.get() + side.x),
                y: crate::contracts::Length::from_finite(rect.y.get() + side.y - raise),
                width: crate::contracts::Length::from_finite(side.width),
                height: crate::contracts::Length::from_finite(side.height),
                colour: side.colour,
            }));
    }
}

fn place_subdocument(
    id: crate::contracts::SubdocumentId,
    subdocuments: &crate::contracts::Subdocuments,
    context: &BandContext<'_>,
    placement: &mut Placement<'_>,
    spans: &mut Vec<Ink>,
    refusals: &mut Vec<Refusal>,
    warnings: &mut Vec<crate::contracts::Warning>,
) -> Result<(), Error> {
    let &BandContext {
        rect,
        edge,
        usable,
        facts,
        ..
    } = context;
    let named = match edge {
        Edge::Top => "top",
        Edge::Bottom => "bottom",
    };
    let Some(tree) = subdocuments.get(id) else {
        return Ok(());
    };

    let mut tree = tree.clone();
    stamp_tree(&mut tree.root, facts, context.bindings, named, warnings);

    let band_measure = crate::contracts::UsableWidth::new(
        crate::contracts::PageSize::try_new(rect.width.get(), 1.0)?,
        crate::contracts::Edges::uniform(crate::contracts::Length::from_finite(0.0)),
    )?;
    let column = crate::layout::flow(tree, band_measure, band_measure, usable)?;
    if column.flattened {
        push_once(warnings, crate::contracts::Warning::FlattenedBlock);
    }

    let (ink_top, ink_bottom) = vertical_ink(column.units.fragments());
    let mut widest = 0.0_f32;
    for fragment in column.units.fragments() {
        let width = fragment_width(fragment);
        widest = widest.max(fragment.x.get() + width);
    }

    let (raise, too_tall) = context.raise_for(ink_top, ink_bottom);
    let overflow = if let Some(needed) = too_tall {
        Some((crate::contracts::Axis::Vertical, needed, rect.height.get()))
    } else if widest > rect.width.get() {
        Some((crate::contracts::Axis::Horizontal, widest, rect.width.get()))
    } else {
        None
    };
    if let Some((axis, needed, available)) = overflow {
        match refusals
            .iter_mut()
            .find(|seen| seen.band == named && seen.axis == axis)
        {
            Some(seen) => {
                seen.count = seen.count.saturating_add(1);

                seen.needed = seen.needed.max(needed);
            }
            None => refusals.push(Refusal {
                band: named,
                axis,
                needed,
                available,
                count: 1,
                first_page: facts.ordinal(),
            }),
        }
        return Ok(());
    }

    place_borders(&column, rect, edge, raise, placement);

    for fragment in column.units.fragments() {
        if fragment.text.is_empty() {
            continue;
        }

        let left = rect.x.get() + fragment.x.get();
        let width = fragment_width(fragment);
        let baseline = rect.y.get() + fragment.y.get() - raise;

        if fragment.painted {
            spans.push(Ink {
                top: baseline - fragment.font_size.get(),
                bottom: baseline,
                left,
                right: left + width,
            });
        }
        let size = fragment.font_size.get();
        let rules = fragment.rules.as_ref();

        placement.out.extend(
            rules
                .and_then(|rules| rules.behind(size))
                .map(|strip| rule_furniture(left, baseline, strip)),
        );
        placement.out.extend(
            fragment
                .painted
                .then(|| text_furniture(fragment, rect.x.get(), baseline)),
        );

        if let Some(rules) = rules.filter(|_| fragment.painted) {
            placement.out.extend(
                rules
                    .marks(size)
                    .map(|mark| decoration_furniture(mark, left, baseline)),
            );
        }
    }
    Ok(())
}

fn fragment_width(fragment: &crate::contracts::FlowFragment) -> f32 {
    fragment.positioned.as_ref().map_or_else(
        || {
            crate::reader_text::measure(fragment.face, &fragment.text, fragment.font_size.get())
                + fragment.tracking.extra(&fragment.text)
        },
        |run| run.advance,
    )
}

fn text_furniture(
    fragment: &crate::contracts::FlowFragment,
    origin: f32,
    baseline: f32,
) -> PlacedFurniture {
    PlacedFurniture::Text {
        text: fragment.text.clone(),
        x: crate::contracts::Length::from_finite(origin + fragment.x.get()),
        baseline: crate::contracts::Length::from_finite(baseline),
        font_size: fragment.font_size,
        face: fragment.face,
        positioned: fragment.positioned.clone(),
        colour: fragment.colour,
        tracking: fragment.tracking,
    }
}

fn rule_furniture(left: f32, baseline: f32, strip: crate::contracts::Strip) -> PlacedFurniture {
    PlacedFurniture::Rule {
        x: crate::contracts::Length::from_finite(left + strip.offset),
        y: crate::contracts::Length::from_finite(baseline + strip.below_baseline),
        width: crate::contracts::Length::from_finite(strip.width),
        height: crate::contracts::Length::from_finite(strip.height),
        colour: strip.colour,
    }
}

fn wave_furniture(left: f32, baseline: f32, wave: crate::contracts::Wave) -> PlacedFurniture {
    PlacedFurniture::Wave {
        ribbon: crate::contracts::WaveRibbon {
            x: crate::contracts::Length::from_finite(left),
            width: crate::contracts::Length::from_finite(wave.width),
            centre: crate::contracts::Length::from_finite(baseline + wave.centre),
            amplitude: crate::contracts::Length::from_finite(wave.amplitude),
            wavelength: crate::contracts::Length::from_finite(wave.wavelength),
            thickness: crate::contracts::Length::from_finite(wave.thickness),
        },
        colour: wave.colour,
    }
}

fn decoration_furniture(mark: crate::contracts::Mark, left: f32, baseline: f32) -> PlacedFurniture {
    match mark {
        crate::contracts::Mark::Band(strip) => rule_furniture(left, baseline, strip),
        crate::contracts::Mark::Wave(wave) => wave_furniture(left, baseline, wave),
    }
}

fn vertical_ink<'a>(
    fragments: impl Iterator<Item = &'a crate::contracts::FlowFragment>,
) -> (f32, f32) {
    fragments.filter(|fragment| !fragment.text.is_empty()).fold(
        (f32::INFINITY, 0.0_f32),
        |(top, bottom), fragment| {
            let (above, below) = fragment.positioned.as_ref().map_or_else(
                || fragment.face.ink_extent(fragment.font_size.get()),
                |run| (run.ink_above, run.ink_below),
            );
            (
                top.min(fragment.y.get() - above),
                bottom.max(fragment.y.get() + below),
            )
        },
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum VerticalFit {
    Raised(f32),

    TooTall(f32),
}

fn vertical_fit(top: f32, bottom: f32, available: f32) -> VerticalFit {
    let excess = bottom - available;
    if excess <= 0.0 {
        VerticalFit::Raised(0.0)
    } else if excess <= top {
        VerticalFit::Raised(excess)
    } else {
        VerticalFit::TooTall(bottom - top.max(0.0))
    }
}

fn vertical_fit_clear(top: f32, bottom: f32, available: f32, clearance: f32) -> VerticalFit {
    let excess = bottom - (available - clearance);
    if excess <= 0.0 {
        VerticalFit::Raised(0.0)
    } else if excess <= top {
        VerticalFit::Raised(excess)
    } else {
        match vertical_fit(top, bottom, available) {
            VerticalFit::Raised(_) => VerticalFit::Raised(top.max(0.0)),
            tall @ VerticalFit::TooTall(_) => tall,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Dressing {
    pub(crate) furniture: Furniture,
    pub(crate) frame: PageFrame,
}

#[derive(Debug)]
pub(crate) struct PageDressings {
    first: Dressing,
    left: Dressing,
    right: Dressing,
}

impl PageDressings {
    pub(crate) fn new(first: Dressing, left: Dressing, right: Dressing) -> Self {
        Self { first, left, right }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.first.furniture.is_empty()
            && self.left.furniture.is_empty()
            && self.right.furniture.is_empty()
    }

    pub(crate) fn for_index(&self, index: usize) -> &Dressing {
        match crate::contracts::PageClass::of_index(index) {
            crate::contracts::PageClass::First => &self.first,
            crate::contracts::PageClass::Left => &self.left,
            crate::contracts::PageClass::Right => &self.right,
        }
    }

    pub(crate) fn classes_sharing(&self, dressing: &Dressing) -> Vec<crate::contracts::PageClass> {
        use crate::contracts::PageClass;
        [
            (PageClass::First, &self.first),
            (PageClass::Left, &self.left),
            (PageClass::Right, &self.right),
        ]
        .into_iter()
        .filter(|(_, held)| *held == dressing)
        .map(|(class, _)| class)
        .collect()
    }

    pub(crate) fn distinct(&self) -> Vec<(crate::contracts::PageClass, &Dressing)> {
        use crate::contracts::PageClass;
        let mut out: Vec<(PageClass, &Dressing)> = Vec::new();
        for (class, dressing) in [
            (PageClass::First, &self.first),
            (PageClass::Left, &self.left),
            (PageClass::Right, &self.right),
        ] {
            if !out.iter().any(|(_, seen)| *seen == dressing) {
                out.push((class, dressing));
            }
        }
        out
    }
}

fn band_name(edge: Edge, classes: &[crate::contracts::PageClass]) -> &'static str {
    use crate::contracts::PageClass;
    let bit = |class: &PageClass| match class {
        PageClass::First => 1_u8,
        PageClass::Left => 2,
        PageClass::Right => 4,
    };
    let mask = classes.iter().fold(0_u8, |mask, class| mask | bit(class));
    match (edge, mask) {
        (Edge::Top, 1) => "the header of the first page",
        (Edge::Top, 2) => "the header of left pages",
        (Edge::Top, 3) => "the header of first and left pages",
        (Edge::Top, 4) => "the header of right pages",
        (Edge::Top, 5) => "the header of first and right pages",
        (Edge::Top, 6) => "the header of left and right pages",
        (Edge::Bottom, 1) => "the footer of the first page",
        (Edge::Bottom, 2) => "the footer of left pages",
        (Edge::Bottom, 3) => "the footer of first and left pages",
        (Edge::Bottom, 4) => "the footer of right pages",
        (Edge::Bottom, 5) => "the footer of first and right pages",
        (Edge::Bottom, 6) => "the footer of left and right pages",

        (Edge::Top, _) => "the header",
        (Edge::Bottom, _) => "the footer",
    }
}

pub(crate) fn push_once(
    warnings: &mut Vec<crate::contracts::Warning>,
    warning: crate::contracts::Warning,
) {
    if !warnings.contains(&warning) {
        warnings.push(warning);
    }
}
