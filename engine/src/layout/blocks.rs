use super::contracts::{Backdrop, BoxPaint, Decoration, OwnBorder, Sink};
use super::inline::{BoxStyle, InlinePiece, Run, emit_pieces, gather};
use super::tables::place_table;
use crate::contracts::{
    BoxNode, BoxTree, Display, Error, FlowUnit, FlowUnits, FragmentTree, InlineContent, Length,
};
use crate::layout::inline::Picture;

pub(crate) fn flow(
    boxes: BoxTree,
    measure: crate::contracts::UsableWidth,

    sheet: crate::contracts::UsableWidth,
    usable: crate::contracts::UsableHeight,
) -> Result<FragmentTree, Error> {
    let mut units = FlowUnits::new();

    let mut cursor = 0.0_f32;

    let mut pending = Collapse::default();
    let mut decorations = Vec::new();
    let mut ignored_borders = 0_usize;
    let mut flattened = false;
    let mut unmeasured_baselines = 0_usize;
    let mut not_enclosing = 0_usize;
    let mut trimmed_leading = (0_usize, 0.0_f32);
    let mut escaped = crate::layout::contracts::Escapes::default();
    let mut overrun = crate::layout::LineOverruns::default();
    let mut refitted = (0_usize, 1.0_f32);
    let mut limited = crate::contracts::ShortestLimits::default();
    let mut columns = crate::layout::contracts::ColumnLosses::default();
    let mut breaks = crate::layout::Breaks::default();
    let requested = break_requests(&boxes.root).saturating_add(row_avoid_requests(&boxes.root));
    let unkept = unkeepable(&boxes.root);

    let radius_declared = radius_requests(&boxes.root);
    let mut sink = Sink {
        breaks: Some(&mut breaks),
        measuring: false,
        units: &mut units,
        usable,
        decorations: &mut decorations,
        ignored_borders: &mut ignored_borders,
        flattened: &mut flattened,
        unmeasured_baselines: &mut unmeasured_baselines,
        not_enclosing: &mut not_enclosing,
        trimmed_leading: &mut trimmed_leading,
        sheet,
        escaped: &mut escaped,
        overrun: &mut overrun,
        refitted: &mut refitted,
        limited: &mut limited,
        columns: &mut columns,
    };

    let canvas = boxes.canvas;
    place(
        boxes.root,
        measure,
        &mut cursor,
        &mut pending,
        &mut sink,
        OwnBorder::Emit,
    )?;

    let content_bottom = cursor;
    pending.flush_into(&mut cursor);

    breaks.unfollowed_sides = breaks
        .points
        .iter()
        .filter(|point| point.unit >= units.len() && point.side.is_some())
        .count();
    breaks.points.retain(|point| point.unit < units.len());

    breaks.ignored = requested
        .saturating_sub(breaks.applied)
        .saturating_add(unkept);

    Ok(FragmentTree {
        breaks,
        units,
        canvas,
        decorations,
        borders_on_rows: ignored_borders,
        flattened,
        columns,
        unmeasured_baselines,
        borders_not_enclosing: not_enclosing,
        radius_declared,
        trimmed_leading,
        escaped,
        overrun,
        refitted,
        limited,
        content_height: Length::try_new(content_bottom, "computing the content height")?,
    })
}

fn asks_for_rounding(node: &BoxNode) -> bool {
    let own_colour =
        !matches!(node.surface, crate::contracts::Surface::Canvas) && node.surface_declared;
    let picture = matches!(
        node.content,
        crate::contracts::InlineContent::Replaced(_)
            | crate::contracts::InlineContent::Placed(_)
            | crate::contracts::InlineContent::Vector(_)
    );

    let highlight = node.display == Display::Inline && node.marks.highlight.is_some();

    let paints =
        own_colour || node.border.any() || picture || highlight || !node.shadows.is_empty();

    paints && node.marks.paints() && !node.border_radius.is_square()
}

fn radius_requests(node: &BoxNode) -> usize {
    node.children
        .iter()
        .map(radius_requests)
        .fold(usize::from(asks_for_rounding(node)), usize::saturating_add)
}

fn break_requests(node: &BoxNode) -> usize {
    let own = [node.page_breaks.before, node.page_breaks.after]
        .iter()
        .filter(|side| side.forces())
        .count();
    node.children
        .iter()
        .map(break_requests)
        .fold(own, usize::saturating_add)
}

fn row_avoid_requests(node: &BoxNode) -> usize {
    tabled_row_avoids(node, false)
}

fn tabled_row_avoids(node: &BoxNode, collected: bool) -> usize {
    let own = if collected && node.display == Display::Row {
        [node.page_breaks.before, node.page_breaks.after]
            .iter()
            .filter(|side| **side == crate::contracts::PageBreak::Avoid)
            .count()
    } else {
        0
    };
    let children_collected =
        node.display == Display::Table || (collected && node.display == Display::RowGroup);
    node.children
        .iter()
        .map(|child| tabled_row_avoids(child, children_collected))
        .fold(own, usize::saturating_add)
}

fn unkeepable(node: &BoxNode) -> usize {
    let column = matches!(node.display, Display::Flex | Display::InlineFlex)
        && node.flex_container.direction == crate::contracts::FlexDirection::Column;
    node.children
        .iter()
        .map(|child| {
            let lost = child.page_breaks.inside == crate::contracts::BreakInside::Avoid
                && (column || child.display == Display::RowGroup);
            unkeepable(child).saturating_add(usize::from(lost))
        })
        .fold(0, usize::saturating_add)
}

#[derive(Clone, Copy)]
pub(super) struct Extent {
    pub(super) first_unit: usize,

    pub(super) first_record: usize,

    pub(super) top: Option<f32>,

    pub(super) empty_top: f32,

    pub(super) ink: bool,
    pub(super) bottom: f32,

    pub(super) left: f32,

    pub(super) width: f32,
}

pub(super) fn begins_at(units: &FlowUnits, extent: &Extent, inside: &[BoxPaint]) -> f32 {
    let first = units
        .as_slice()
        .get(extent.first_unit)
        .map_or(extent.empty_top, |unit| unit.top().get());
    inside
        .iter()
        .filter(|paint| paint.members().contains(&extent.first_unit))
        .filter_map(|paint| paint.vertical().map(|(top, _)| top))
        .fold(first, f32::min)
}

fn backdrop_paint(
    surface: crate::contracts::Surface,
    border: crate::contracts::BorderEdges,
) -> Option<super::contracts::FillPaint> {
    match surface {
        crate::contracts::Surface::Canvas => None,
        crate::contracts::Surface::Colour(colour) => {
            Some(super::contracts::FillPaint::Solid(colour))
        }
        crate::contracts::Surface::Radial(image) => {
            Some(super::contracts::FillPaint::Radial(image, border))
        }
    }
}

pub(super) fn record_border(
    border: crate::contracts::BorderEdges,
    surface: crate::contracts::Surface,
    paints: bool,
    sink: &mut Sink<'_>,
    own: OwnBorder,
    extent: Extent,
    rounding: Option<&super::rounding::RoundingAsk>,
) -> Result<(), Error> {
    let coloured = !matches!(surface, crate::contracts::Surface::Canvas);
    let anything = border.any() || paints || coloured;
    if !anything || own == OwnBorder::CallerRecords {
        return Ok(());
    }

    let border = if extent.ink {
        border
    } else {
        crate::contracts::BorderEdges::default()
    };

    let members: Vec<usize> = (extent.first_unit..sink.units.len()).collect();

    let held = members.clone();

    let members = if members.is_empty() {
        let top = extent.top.unwrap_or(extent.empty_top);
        let anchor = FlowUnit::box_anchor(
            Length::try_new(top, "an empty box's anchor top")?,
            Length::try_new(
                (extent.bottom - top).max(0.0),
                "an empty box's anchor height",
            )?,
            crate::contracts::Band::of(surface, extent.left, extent.width)?,
        )?;
        let index = sink.units.len();

        match sink.units.push(anchor) {
            Ok(()) => vec![index],

            Err(Error::FlowOutOfOrder { .. }) => {
                *sink.not_enclosing = sink.not_enclosing.saturating_add(1);
                return Ok(());
            }

            Err(other) => return Err(other),
        }
    } else {
        members
    };

    let inside = sink
        .decorations
        .get(extent.first_record..)
        .unwrap_or_default();
    let box_top = extent
        .top
        .unwrap_or_else(|| begins_at(sink.units, &extent, inside));

    let round = super::rounding::decide(
        rounding,
        sink.breaks.is_some(),
        &super::rounding::Placed {
            border,
            units: &*sink.units,
            members: &held,
            inside,
            id: sink.decorations.len(),
            width: extent.width,
            top: box_top,
            bottom: extent.bottom,
        },
    );

    if let Some(paint) = backdrop_paint(surface, border) {
        let fill = Backdrop::new(
            Length::try_new(box_top, "a backdrop's top")?,
            Length::try_new(extent.bottom, "a backdrop's bottom")?,
            Length::try_new(extent.left, "a backdrop's left")?,
            Length::try_new(extent.width, "a backdrop's width")?,
            paint,
            members.clone(),
        )?;
        sink.decorations.push(BoxPaint::Fill(match round {
            Some(round) => fill.rounded_as(round),
            None => fill,
        }));
    }
    if !border.any() {
        return Ok(());
    }
    let top = match extent.top {
        Some(value) => Some(Length::try_new(value, "a decoration's top")?),
        None => None,
    };

    match Decoration::new(
        top,
        Length::try_new(extent.bottom, "a decoration's bottom")?,
        Length::try_new(extent.left, "a decoration's left")?,
        Length::try_new(extent.width, "a decoration's width")?,
        border,
        members,
        sink.units,
    ) {
        Ok(decoration) => sink.decorations.push(BoxPaint::Border(match round {
            Some(round) => decoration.rounded_as(round),
            None => decoration,
        })),
        Err(Error::DecorationExtentDisagreesWithMembers { .. }) => {
            *sink.not_enclosing = sink.not_enclosing.saturating_add(1);
        }

        Err(other) => return Err(other),
    }
    Ok(())
}

#[allow(
    clippy::too_many_lines,
    reason = "one inward/outward box walk owns the paired box-model geometry; splitting it would duplicate or conceal that lifecycle"
)]
pub(super) fn place(
    mut node: BoxNode,
    outer: crate::contracts::UsableWidth,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
    own: OwnBorder,
) -> Result<(), Error> {
    let node_left_inset = node.border.left.used_width() + node.padding.left.get();
    let node_right_inset = node.border.right.used_width() + node.padding.right.get();
    let filled = outer.extent()
        - node.margin.left.get()
        - node.margin.right.get()
        - node_left_inset
        - node_right_inset;

    let declared_content = |declared: f32| match node.box_sizing {
        crate::contracts::BoxSizing::ContentBox => declared,
        crate::contracts::BoxSizing::BorderBox => {
            (declared - node_left_inset - node_right_inset).max(0.0)
        }
    };
    let available = match node.width {
        crate::contracts::Width::Auto => filled,
        crate::contracts::Width::Fixed(spacing) => {
            declared_content(spacing.resolve(node.font_size)?.get())
        }

        crate::contracts::Width::Percent(fraction) => declared_content(outer.extent() * fraction),
    };

    let is_picture = matches!(
        node.content,
        crate::contracts::InlineContent::Placed(_) | crate::contracts::InlineContent::Vector(_)
    );
    let resolve_bound =
        |bound: crate::contracts::Width| -> Result<Option<f32>, crate::contracts::Error> {
            Ok(match bound {
                crate::contracts::Width::Auto => None,
                crate::contracts::Width::Fixed(spacing) => {
                    Some(declared_content(spacing.resolve(node.font_size)?.get()))
                }
                crate::contracts::Width::Percent(fraction) => {
                    Some(declared_content(outer.extent() * fraction))
                }
            })
        };
    let (max, min) = if is_picture {
        (None, None)
    } else {
        (
            resolve_bound(node.max_width)?,
            resolve_bound(node.min_width)?,
        )
    };
    let available = super::widths::bounded_width(available, max, min);

    let left_margin = super::widths::resolved_left_margin(
        outer.extent(),
        available,
        node_left_inset + node_right_inset,
        super::widths::FixedSides {
            left: node.margin.left.get(),
            right: node.margin.right.get(),
        },
        node.auto_margins,
    );
    let left = outer.left() + left_margin + node_left_inset;

    let painted_left = left - node_left_inset;
    let painted_extent = available + node_left_inset + node_right_inset;

    let paints = node.paints
        || node.border.left.used_width() > 0.0
        || node.border.right.used_width() > 0.0
        || node.border.top.used_width() > 0.0
        || node.border.bottom.used_width() > 0.0;

    let ring_reach = node
        .outline
        .map_or(0.0, |outline| outline.outward().max(0.0));
    record_if_off_the_sheet(
        sink,
        painted_left - ring_reach,
        painted_extent + 2.0 * ring_reach,
        node.width,
        node.min_width,
        paints || node.outline.is_some(),
    );

    let node_paints = node.paints;
    let node_ink = node.marks.paints();
    let node_outline = node.outline;
    let node_shadows = std::mem::take(&mut node.shadows);
    let node_style = BoxStyle {
        lines: if matches!(node.display, Display::Flex | Display::InlineFlex) {
            crate::contracts::LineLimits::default()
        } else {
            node.page_breaks.lines
        },

        marks: node.marks.clone(),
        white_space: node.white_space,
        tab_size: node.tab_size,
        word_wrap: node.word_wrap,
        link: node.link.clone(),
        face: node.face,
        authored_face: node.authored_face.clone(),
        font_size: node.font_size,
        line_height: node.line_height,
        text_indent: node.text_indent,
        text_align: node.text_align,
        text_align_last: node.text_align_last,
        colour: node.colour,
        surface: node.surface,
        band: crate::contracts::Band::of(node.surface, painted_left, painted_extent)?,
    };

    let mut indent = node_style.text_indent;

    let first_unit = sink.units.len();
    let first_record = sink.decorations.len();

    let own_border = node.border;
    let inside = node.page_breaks.inside;

    let wants_floor = node.min_height > 0.0;
    pending.absorb(node.margin.top.get());

    let border_box_top = if node.border.top.used_width() > 0.0 || node.padding.top.get() > 0.0 {
        pending.flush_into(cursor);
        let top = *cursor;
        *cursor += node.border.top.used_width() + node.padding.top.get();
        Some(top)
    } else if wants_floor {
        pending.flush_into(cursor);
        Some(*cursor)
    } else {
        None
    };
    let content_start = *cursor;

    if let Some(anchor) = node.anchor {
        let at_left =
            crate::contracts::Length::try_new(painted_left, "a fragment mark's left edge")?;
        match border_box_top {
            Some(top) => sink.units.mark_next_at(
                anchor,
                at_left,
                crate::contracts::Length::try_new(top, "a fragment mark's top edge")?,
            ),
            None => sink.units.mark_next(anchor, at_left),
        }
    }

    let mut inline: Vec<InlinePiece> = Vec::new();

    let mut bottom_edge = node.border.bottom.used_width() + node.padding.bottom.get();

    let content_floor = if node.box_sizing == crate::contracts::BoxSizing::BorderBox {
        (node.min_height - bottom_edge - node.border.top.used_width() - node.padding.top.get())
            .max(0.0)
    } else {
        node.min_height
    };
    let node_display = node.display;
    let asks = asks_for_rounding(&node);
    let radius_spec = node.border_radius;
    let (padding_top, padding_bottom) = (node.padding.top.get(), node.padding.bottom.get());
    let mut laid_as_columns = false;

    let share = crate::contracts::Spacing::points;
    let image_width = match node.width {
        crate::contracts::Width::Percent(_) => crate::contracts::Width::Fixed(share(available)),
        kept @ (crate::contracts::Width::Auto | crate::contracts::Width::Fixed(_)) => kept,
    };
    let image_max_width = match (node.width, node.max_width) {
        (crate::contracts::Width::Percent(_), crate::contracts::Width::Percent(fraction)) => {
            crate::contracts::Width::Fixed(share(filled * fraction))
        }
        (crate::contracts::Width::Auto | crate::contracts::Width::Fixed(_), cap)
        | (
            crate::contracts::Width::Percent(_),
            cap @ (crate::contracts::Width::Auto | crate::contracts::Width::Fixed(_)),
        ) => cap,
    };
    let picture_style = node.picture_style;
    let flex_container = node.flex_container;

    let column_count = node.column_count;
    let column_width = node.column_width;
    let column_gap = node.column_gap;
    let column_rule = node.column_rule;
    let BoxNode {
        content,
        children,
        marker,
        ..
    } = node;

    let marker = match marker {
        Some(marker) if marker.placement == crate::contracts::ListPosition::Inside => {
            inline.extend(super::markers::inside_pieces(marker, &node_style)?);
            None
        }
        other => other,
    };

    #[allow(
        clippy::match_same_arms,
        reason = "distinct cases whose bodies coincide; merging couples them"
    )]
    match content {
        InlineContent::Text(text) => inline.push(InlinePiece::Run(Run::of(&node_style, text))),

        InlineContent::Placed(image) => {
            inline.push(InlinePiece::Image(
                Picture::new(
                    image,
                    node_style.link.clone(),
                    image_width,
                    image_max_width,
                    picture_style,
                    node_style.font_size,
                )
                .seen(&node_style.marks),
            ));
        }

        InlineContent::Vector(graphic) => {
            inline.push(InlinePiece::Image(
                Picture::vector(
                    graphic,
                    node_style.link.clone(),
                    image_width,
                    image_max_width,
                    picture_style,
                    node_style.font_size,
                )
                .seen(&node_style.marks),
            ));
        }

        InlineContent::Replaced(_) => {}

        InlineContent::ForcedBreak => {}
        InlineContent::Empty => {}
    }

    if matches!(node_display, Display::Flex | Display::InlineFlex) {
        emit_pieces(
            &mut inline,
            &node_style,
            &mut indent,
            left,
            available,
            cursor,
            pending,
            sink,
        )?;
        match flex_container.direction {
            crate::contracts::FlexDirection::Row => super::flex::place_row(
                children,
                flex_container,
                node_style.band,
                left,
                available,
                cursor,
                pending,
                sink,
            )?,
            crate::contracts::FlexDirection::Column => super::flex::place_column(
                children,
                flex_container,
                left,
                available,
                cursor,
                pending,
                sink,
            )?,
        }
    } else if let Some(count) =
        page_multicol_count(column_count, column_width, column_gap, available, sink)
    {
        laid_as_columns = true;
        emit_pieces(
            &mut inline,
            &node_style,
            &mut indent,
            left,
            available,
            cursor,
            pending,
            sink,
        )?;
        super::columns::place_columns(
            children,
            &node_style,
            count,
            column_gap.resolve(available),
            node_style.band,
            left,
            available,
            column_rule,
            cursor,
            pending,
            sink,
        )?;
    } else {
        place_children(
            children,
            &mut inline,
            &node_style,
            &mut indent,
            left,
            available,
            cursor,
            pending,
            sink,
        )?;
    }
    emit_pieces(
        &mut inline,
        &node_style,
        &mut indent,
        left,
        available,
        cursor,
        pending,
        sink,
    )?;

    if let Some(marker) = marker {
        super::markers::attach(
            marker,
            &node_style,
            painted_left,
            first_unit,
            cursor,
            pending,
            sink,
        )?;
    }

    if wants_floor {
        let used = *cursor + pending.value() - content_start;

        pending.flush_into(cursor);
        bottom_edge += (content_floor - used).max(0.0);
    }

    let empty_top = close_bottom_edge(bottom_edge, cursor, pending);
    sink.keep(inside, first_unit, border_box_top, *cursor);
    let extent = Extent {
        first_unit,
        first_record,
        top: border_box_top,
        empty_top,
        ink: node_ink,
        bottom: *cursor,

        left: left - node_left_inset,
        width: available + node_left_inset + node_right_inset,
    };

    let first_own = sink.decorations.len();
    record_border(
        own_border,
        node_style.surface,
        node_paints,
        sink,
        own,
        extent,
        Some(&super::rounding::RoundingAsk {
            spec: radius_spec,
            font_size: node_style.font_size,
            plain: (matches!(node_display, Display::Block)
                || matches!(flex_container.wrap, crate::contracts::FlexWrap::Grid(_)))
                && !is_picture
                && !laid_as_columns
                && asks,
            padding_top,
            padding_bottom,
        }),
    )?;
    super::box_outline::record(node_outline, sink, own, extent)?;
    super::box_shadow::record(&node_shadows, first_own, sink, own, extent)?;

    pending.absorb(node.margin.bottom.get());
    Ok(())
}

fn page_multicol_count(
    column_count: Option<u32>,
    column_width: Option<crate::contracts::Length>,
    column_gap: crate::contracts::ColumnGapBox,
    available: f32,
    sink: &mut Sink<'_>,
) -> Option<usize> {
    let used = super::columns::used_columns(
        column_count,
        column_width.map(crate::contracts::Length::get),
        column_gap.resolve(available),
        available,
    );
    let count = usize::try_from(used.count)
        .ok()
        .filter(|count| *count >= 2)?;
    if sink.breaks.is_some() {
        if used.clamped {
            sink.columns.width_clamped = sink.columns.width_clamped.saturating_add(1);
        }
        Some(count)
    } else {
        sink.columns.nested = sink.columns.nested.saturating_add(1);
        if matches!(column_gap, crate::contracts::ColumnGapBox::Percent(_)) {
            sink.columns.nested_gaps = sink.columns.nested_gaps.saturating_add(1);
        }
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn place_children(
    children: Vec<BoxNode>,
    inline: &mut Vec<InlinePiece>,
    node_style: &BoxStyle,
    indent: &mut f32,
    left: f32,
    available: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let mut stack = vec![children.into_iter()];
    while let Some(siblings) = stack.last_mut() {
        let Some(child) = siblings.next() else {
            stack.pop();
            continue;
        };
        if child.display == Display::Inline
            && child.content == InlineContent::Empty
            && !child.children.is_empty()
        {
            if let Some(anchor) = child.anchor {
                inline.push(InlinePiece::Mark(anchor));
            }
            stack.push(child.children.into_iter());
            continue;
        }

        let breaks_pages = child.content == InlineContent::ForcedBreak
            || !matches!(
                child.display,
                Display::Inline | Display::InlineFlex | Display::InlineBlock
            );
        let (before, after) = if breaks_pages {
            (child.page_breaks.before, child.page_breaks.after)
        } else {
            Default::default()
        };
        let starts_block = matches!(
            child.display,
            Display::Block
                | Display::Flex
                | Display::Table
                | Display::RowGroup
                | Display::Row
                | Display::Cell
        ) && child.content != InlineContent::ForcedBreak;
        if starts_block || before != crate::contracts::PageBreak::Auto {
            let mut marks = Vec::new();
            if starts_block {
                while let Some(InlinePiece::Mark(anchor)) = inline.last() {
                    marks.push(*anchor);
                    inline.pop();
                }
            }
            emit_pieces(
                inline, node_style, indent, left, available, cursor, pending, sink,
            )?;
            if before != crate::contracts::PageBreak::Auto {
                sink.request_break(before, cursor, pending);
            }
            for anchor in marks.into_iter().rev() {
                sink.units
                    .mark_next(anchor, Length::try_new(left, "a wrapper's left edge")?);
            }
        }

        match child.display {
            _ if child.content == InlineContent::ForcedBreak => {
                if let Some(anchor) = child.anchor {
                    inline.push(InlinePiece::Mark(anchor));
                }
                inline.push(InlinePiece::Break);
            }
            Display::Inline => gather(child, inline, sink.flattened),
            Display::InlineFlex => inline.push(InlinePiece::Flex(Box::new(child))),
            Display::InlineBlock => inline.push(InlinePiece::InlineBlock(Box::new(child))),

            Display::Table => {
                place_table(child, left, available, cursor, pending, sink)?;

                *indent = 0.0;
            }

            Display::Column | Display::ColumnGroup => {}
            Display::Block | Display::Flex | Display::RowGroup | Display::Row | Display::Cell => {
                place(
                    child,
                    crate::contracts::UsableWidth::span(left, available)?,
                    cursor,
                    pending,
                    sink,
                    OwnBorder::Emit,
                )?;
                *indent = 0.0;
            }
        }
        if after != crate::contracts::PageBreak::Auto {
            emit_pieces(
                inline, node_style, indent, left, available, cursor, pending, sink,
            )?;
            sink.request_break(after, cursor, pending);
        }
    }
    Ok(())
}

fn close_bottom_edge(bottom_edge: f32, cursor: &mut f32, pending: &mut Collapse) -> f32 {
    if bottom_edge > 0.0 {
        pending.flush_into(cursor);
        let top = *cursor;
        *cursor += bottom_edge;
        return top;
    }
    *cursor
}

#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Collapse {
    largest_positive: f32,
    most_negative: f32,
}

impl Collapse {
    pub(super) fn absorb(&mut self, margin: f32) {
        if margin >= 0.0 {
            self.largest_positive = self.largest_positive.max(margin);
        } else {
            self.most_negative = self.most_negative.min(margin);
        }
    }

    const fn value(self) -> f32 {
        self.largest_positive + self.most_negative
    }

    pub(super) fn flush_into(&mut self, cursor: &mut f32) {
        *cursor += self.value();
        *self = Self::default();
    }
}

fn record_if_off_the_sheet(
    sink: &mut Sink<'_>,
    painted_left: f32,
    painted_extent: f32,
    width: crate::contracts::Width,
    min_width: crate::contracts::Width,
    paints: bool,
) {
    if !paints {
        return;
    }

    let declared = matches!(
        width,
        crate::contracts::Width::Fixed(_) | crate::contracts::Width::Percent(_)
    ) || matches!(
        min_width,
        crate::contracts::Width::Fixed(_) | crate::contracts::Width::Percent(_)
    );
    sink.escaped.record(
        painted_left,
        painted_left + painted_extent,
        sink.sheet,
        declared,
    );
}
