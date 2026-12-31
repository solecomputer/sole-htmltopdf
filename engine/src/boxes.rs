use crate::contracts::{BoxNode, BoxTree, Spacing, StyledNode, StyledTree};

pub(crate) fn build_with_fonts(
    styled: StyledTree,
    warnings: &mut Vec<crate::contracts::Warning>,
    fonts: Option<&crate::font::FontTable>,
) -> Result<BoxTree, crate::contracts::Error> {
    let mut inline_borders = 0_usize;
    let mut refused_text: Vec<(&'static str, String)> = Vec::new();
    let mut unfound = Unfound::default();
    let canvas = canvas_of(&styled.root);
    let mut root = build_node(
        styled.root,
        &mut inline_borders,
        fonts,
        &mut refused_text,
        &mut unfound,
    )?;
    let mut clamped_spans = 0_usize;
    clamp_grid(&mut root, &mut clamped_spans);
    if clamped_spans > 0 {
        warnings.push(crate::contracts::Warning::ColspanClamped {
            count: clamped_spans,
        });
    }
    if let Some(first) = unfound.first {
        warnings.push(crate::contracts::Warning::FontFamiliesUnavailable {
            count: unfound.count,
            first,
        });
    }

    if inline_borders > 0 {
        warnings.push(crate::contracts::Warning::BorderOnInlineBox {
            count: inline_borders,
        });
    }
    for reason in [
        "it contains an explicit bidi-formatting control",
        "right-to-left or mixed-direction shaping is outside this bounded slice",
        "its script is outside Latin, Greek, Cyrillic, Common and Inherited",
    ] {
        let matching = refused_text
            .iter()
            .filter(|(observed, _)| *observed == reason)
            .collect::<Vec<_>>();
        if let Some((_, first)) = matching.first() {
            warnings.push(crate::contracts::Warning::AuthoredTextRefused {
                count: matching.len(),
                reason,
                first: first.chars().take(80).collect(),
            });
        }
    }
    Ok(BoxTree { root, canvas })
}

#[derive(Default)]
struct Unfound {
    count: usize,
    first: Option<String>,
}

impl Unfound {
    fn note(&mut self, text: &str, families: &[String]) {
        let settled = families
            .iter()
            .any(|name| crate::metrics::family_named(name).is_some());
        if families.is_empty() || settled || text.trim().is_empty() {
            return;
        }
        self.count = self.count.saturating_add(1);
        if self.first.is_none() {
            self.first = Some(families.join(", ").chars().take(80).collect());
        }
    }
}

fn canvas_of(root: &crate::contracts::StyledNode) -> Option<crate::contracts::Rgb> {
    fn surface(node: &crate::contracts::StyledNode) -> Option<crate::contracts::Rgb> {
        match node.style.surface {
            crate::contracts::Surface::Canvas | crate::contracts::Surface::Radial(_) => None,
            crate::contracts::Surface::Colour(colour) => Some(colour),
        }
    }
    fn named<'tree>(
        node: &'tree crate::contracts::StyledNode,
        tag: &str,
    ) -> Option<&'tree crate::contracts::StyledNode> {
        node.children
            .iter()
            .find(|child| child.tag.as_deref() == Some(tag))
    }

    let html = named(root, "html").unwrap_or(root);
    surface(html).or_else(|| named(html, "body").and_then(surface))
}

struct Pending {
    built: BoxNode,
    children: Vec<StyledNode>,
    list: crate::contracts::ListStyle,
}

#[must_use = "child resolution may fail"]
fn build_node(
    node: StyledNode,
    inline_borders: &mut usize,
    fonts: Option<&crate::font::FontTable>,
    refused_text: &mut Vec<(&'static str, String)>,
    unfound: &mut Unfound,
) -> Result<BoxNode, crate::contracts::Error> {
    let mut pending = prepare(node, inline_borders, fonts, refused_text, unfound)?;
    populate(&mut pending, inline_borders, fonts, refused_text, unfound)?;
    Ok(pending.built)
}

#[must_use = "descendant measurements may fail"]
fn populate(
    pending: &mut Pending,
    inline_borders: &mut usize,
    fonts: Option<&crate::font::FontTable>,
    refused_text: &mut Vec<(&'static str, String)>,
    unfound: &mut Unfound,
) -> Result<(), crate::contracts::Error> {
    pending.built.children = build_node_children(
        pending.built.display,
        std::mem::take(&mut pending.children),
        &pending.list,
        inline_borders,
        fonts,
        refused_text,
        unfound,
    )?;
    Ok(())
}

#[allow(
    clippy::too_many_lines,
    reason = "one box literal and the resolution of each of its fields"
)]
#[inline(never)]
#[must_use = "box measurements may fail"]
fn prepare(
    mut node: StyledNode,
    inline_borders: &mut usize,
    fonts: Option<&crate::font::FontTable>,
    refused_text: &mut Vec<(&'static str, String)>,
    unfound: &mut Unfound,
) -> Result<Box<Pending>, crate::contracts::Error> {
    let font_size = node.style.font_size;
    if hides_as_empty_cell(&node) {
        node.style.border = crate::contracts::BorderEdges::default();
        node.style.surface = crate::contracts::Surface::Canvas;
        node.style.surface_declared = false;
        node.style.paints = false;
        node.style.shadows.clear();
    }
    let flex_container = crate::contracts::BoxFlexContainer {
        direction: node.style.flex_container.direction,
        wrap: node.style.flex_container.wrap,
        justify: node.style.flex_container.justify,
        align_items: node.style.flex_container.align_items,
        row_gap: node.style.flex_container.row_gap.resolve(font_size)?,

        column_gap: column_gap_box(node.style.column_gap, font_size, Spacing::points(0.0))?,
    };
    let flex_item = crate::contracts::BoxFlexItem {
        grow: node.style.flex_item.grow,
        shrink: node.style.flex_item.shrink,
        basis: match node.style.flex_item.basis {
            crate::contracts::FlexBasis::Auto => crate::contracts::BoxFlexBasis::Auto,
            crate::contracts::FlexBasis::Content => crate::contracts::BoxFlexBasis::Content,
            crate::contracts::FlexBasis::Fixed(value) => {
                crate::contracts::BoxFlexBasis::Fixed(value.resolve(font_size)?)
            }
            crate::contracts::FlexBasis::Percent(value) => {
                crate::contracts::BoxFlexBasis::Percent(value)
            }
        },
        align_self: node.style.flex_item.align_self,
    };

    let inline = node.style.display == crate::contracts::Display::Inline;
    let border = if inline && node.style.border.any() {
        *inline_borders = inline_borders.saturating_add(1);
        crate::contracts::BorderEdges::default()
    } else {
        node.style.border
    };

    let content = match (
        node.tag.as_deref(),
        node.text.take(),
        node.image.take(),
        node.graphic.take(),
    ) {
        (Some("br"), _, _, _) => crate::contracts::InlineContent::ForcedBreak,
        (_, _, _, Some(graphic)) => crate::contracts::InlineContent::Vector(graphic),
        (_, _, Some(request), None) => crate::contracts::InlineContent::Replaced(Box::new(request)),
        (_, Some(text), _, None) => {
            crate::contracts::InlineContent::Text(node.style.text_transform.apply(&text))
        }
        (_, None, _, None) => crate::contracts::InlineContent::Empty,
    };
    let authored_face = if let crate::contracts::InlineContent::Text(text) = &content {
        if let Err(reason) = crate::font::text_admission(text) {
            let asked = fonts.is_some_and(|fonts| {
                fonts
                    .select(
                        &node.style.font_families,
                        node.style.font_weight,
                        node.style.font_style,
                    )
                    .is_some()
            });
            if asked {
                refused_text.push((reason, text.clone()));
            } else {
                unfound.note(text, &node.style.font_families);
            }
            None
        } else {
            let face = fonts.and_then(|fonts| {
                fonts.select_for_text(
                    &node.style.font_families,
                    node.style.font_weight,
                    node.style.font_style,
                    text,
                )
            });
            if face.is_none() {
                unfound.note(text, &node.style.font_families);
            }
            face
        }
    } else {
        fonts.and_then(|fonts| {
            fonts.select(
                &node.style.font_families,
                node.style.font_weight,
                node.style.font_style,
            )
        })
    };
    let declared_cell_height = cell_declared_height(&node.style, font_size)?;

    let is_picture = matches!(
        content,
        crate::contracts::InlineContent::Replaced(_) | crate::contracts::InlineContent::Vector(_)
    );
    let (min_height, picture_style) = if is_picture {
        (
            0.0,
            crate::contracts::PictureStyle {
                fit: node.style.object_fit,
                position: node.style.object_position,
                heights: crate::contracts::PictureHeights {
                    height: node.style.height,
                    min: node.style.min_height,
                    max: node.style.max_height,
                },
            },
        )
    } else {
        (
            block_minimum_height(&node.style, font_size)?,
            crate::contracts::PictureStyle::default(),
        )
    };
    let declared_table_height = table_declared_height(&node.style, font_size)?;
    let caption_side =
        (node.tag.as_deref() == Some("caption")).then_some(node.style.table.caption_side);

    let column_span = if node.style.display == crate::contracts::Display::Cell {
        node.span
    } else {
        crate::contracts::ColumnSpan::ONE
    };
    Ok(Box::new(Pending {
        built: BoxNode {
            link: node.link,
            anchor: node.anchor,

            content,
            font_size,
            margin: node.style.margin.resolve(font_size)?,
            auto_margins: node.style.auto_margins,
            padding: node.style.padding.resolve(font_size)?,

            border,
            line_height: node.style.line_height.resolve(font_size)?,
            text_indent: node.style.text_indent.resolve(font_size)?.get(),
            column_count: node.style.column_count,

            column_width: node
                .style
                .column_width
                .map(|width| width.resolve(font_size))
                .transpose()?,
            column_gap: column_gap_box(node.style.column_gap, font_size, Spacing::em(1.0))?,
            column_rule: node.style.column_rule,
            outline: node.style.outline,

            shadows: node.style.shadows.clone(),

            width: node.style.width,
            box_sizing: node.style.box_sizing,
            declared_cell_height,
            column_span,
            declared_table_height,
            caption_side,
            page_breaks: node.style.page_breaks,
            display: node.style.display,
            flex_container,
            flex_item,
            text_align: node.style.text_align,
            text_align_last: node.style.text_align_last,

            face: crate::metrics::Face::resolve(
                node.style.font_family,
                node.style.font_weight,
                node.style.font_style,
            ),
            authored_face,

            colour: node.style.colour,
            marks: node.style.marks,
            white_space: node.style.white_space,
            tab_size: node.style.tab_size,
            word_wrap: crate::contracts::WordWrap::of(
                node.style.overflow_wrap,
                node.style.word_break,
            ),
            max_width: node.style.max_width,
            min_width: node.style.min_width,
            min_height,
            picture_style,
            border_radius: node.style.border_radius,
            table: node.style.table,

            surface: match node.style.surface {
                crate::contracts::Surface::Radial(_) if !node.style.surface_declared => {
                    crate::contracts::Surface::Canvas
                }
                surface @ (crate::contracts::Surface::Colour(_)
                | crate::contracts::Surface::Canvas
                | crate::contracts::Surface::Radial(_)) => surface,
            },
            surface_declared: node.style.surface_declared,
            paints: node.style.paints,
            marker: None,
            children: Vec::new(),
        },
        children: node.children,
        list: node.style.list,
    }))
}

fn hides_as_empty_cell(node: &StyledNode) -> bool {
    node.style.display == crate::contracts::Display::Cell
        && node.style.table.empty_cells == crate::contracts::EmptyCells::Hide
        && node.style.table.borders == crate::contracts::BorderModel::Separate
        && node.children.iter().all(|child| {
            let collapses = matches!(
                node.style.white_space,
                crate::contracts::WhiteSpace::Normal | crate::contracts::WhiteSpace::Nowrap
            );
            child.tag.is_none()
                && child.text.as_deref().is_none_or(|text| {
                    text.is_empty()
                        || (collapses
                            && text
                                .chars()
                                .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{000C}')))
                })
        })
}

fn build_node_children(
    display: crate::contracts::Display,
    children: Vec<StyledNode>,
    parent: &crate::contracts::ListStyle,
    inline_borders: &mut usize,
    fonts: Option<&crate::font::FontTable>,
    refused_text: &mut Vec<(&'static str, String)>,
    unfound: &mut Unfound,
) -> Result<Vec<BoxNode>, crate::contracts::Error> {
    use crate::contracts::Display;
    if display != Display::Table {
        let orders: Vec<i32> = children
            .iter()
            .map(|child| child.style.flex_item.order)
            .collect();
        let mut built = build_children(
            children,
            parent,
            inline_borders,
            fonts,
            refused_text,
            unfound,
        )?;
        if matches!(display, Display::Flex | Display::InlineFlex) && orders.len() == built.len() {
            let mut keyed: Vec<(i32, BoxNode)> = orders.into_iter().zip(built).collect();
            keyed.sort_by_key(|(order, _)| *order);
            built = keyed.into_iter().map(|(_, node)| node).collect();
        }
        return Ok(built);
    }
    let (mut columns, rest) =
        columns_first(children, inline_borders, fonts, refused_text, unfound)?;
    columns.extend(build_children(
        rest,
        parent,
        inline_borders,
        fonts,
        refused_text,
        unfound,
    )?);
    Ok(columns)
}

#[inline(never)]
#[must_use = "column construction may fail"]
fn columns_first(
    children: Vec<StyledNode>,
    inline_borders: &mut usize,
    fonts: Option<&crate::font::FontTable>,
    refused_text: &mut Vec<(&'static str, String)>,
    unfound: &mut Unfound,
) -> Result<(Vec<BoxNode>, Vec<StyledNode>), crate::contracts::Error> {
    use crate::contracts::Display;
    let mut columns: Vec<BoxNode> = Vec::new();
    let mut rest: Vec<StyledNode> = Vec::new();
    for child in children {
        match child.style.display {
            Display::Column => push_column(
                child,
                &mut rest,
                &mut columns,
                inline_borders,
                fonts,
                refused_text,
                unfound,
            )?,
            Display::ColumnGroup => {
                let mut group = child;
                let (cols, others): (Vec<StyledNode>, Vec<StyledNode>) =
                    std::mem::take(&mut group.children)
                        .into_iter()
                        .partition(|node| node.style.display == Display::Column);
                rest.extend(others);
                if cols.is_empty() {
                    push_column(
                        group,
                        &mut rest,
                        &mut columns,
                        inline_borders,
                        fonts,
                        refused_text,
                        unfound,
                    )?;
                } else {
                    for column in cols {
                        push_column(
                            column,
                            &mut rest,
                            &mut columns,
                            inline_borders,
                            fonts,
                            refused_text,
                            unfound,
                        )?;
                    }
                }
            }
            Display::Block
            | Display::Inline
            | Display::Flex
            | Display::InlineFlex
            | Display::InlineBlock
            | Display::Table
            | Display::RowGroup
            | Display::Row
            | Display::Cell => rest.push(child),
        }
    }
    Ok((columns, rest))
}

fn push_column(
    mut column: StyledNode,
    rest: &mut Vec<StyledNode>,
    out: &mut Vec<BoxNode>,
    inline_borders: &mut usize,
    fonts: Option<&crate::font::FontTable>,
    refused_text: &mut Vec<(&'static str, String)>,
    unfound: &mut Unfound,
) -> Result<(), crate::contracts::Error> {
    let span = column.span;
    rest.append(&mut column.children);
    let built = build_node(column, inline_borders, fonts, refused_text, unfound)?;
    push_columns(built, span, out);
    Ok(())
}

fn clamp_grid(node: &mut BoxNode, clamped: &mut usize) {
    if node.display == crate::contracts::Display::Row {
        clamp_row(&mut node.children, clamped);
    }
    for child in &mut node.children {
        clamp_grid(child, clamped);
    }
}

fn clamp_row(cells: &mut [BoxNode], clamped: &mut usize) {
    let bound = crate::contracts::ColumnSpan::MAX;
    let mut start = 0_usize;
    for cell in cells
        .iter_mut()
        .filter(|cell| cell.display == crate::contracts::Display::Cell)
    {
        let requested = cell.column_span.get();
        let room = bound.saturating_sub(start).max(1);
        let effective = requested.min(room);
        if effective != requested {
            cell.column_span = crate::contracts::ColumnSpan::clamped(effective);
            *clamped = clamped.saturating_add(1);
        }
        start = start.saturating_add(effective);
    }
}

fn push_columns(mut built: BoxNode, span: crate::contracts::ColumnSpan, out: &mut Vec<BoxNode>) {
    built.display = crate::contracts::Display::Column;
    for _ in 1..span.get() {
        out.push(built.clone());
    }
    out.push(built);
}

fn build_children(
    children: Vec<StyledNode>,
    parent: &crate::contracts::ListStyle,
    inline_borders: &mut usize,
    fonts: Option<&crate::font::FontTable>,
    refused_text: &mut Vec<(&'static str, String)>,
    unfound: &mut Unfound,
) -> Result<Vec<BoxNode>, crate::contracts::Error> {
    let mut numbering = if parent.reversed {
        let items = children
            .iter()
            .filter(|child| child.style.list.item)
            .count();
        crate::list_markers::Numbering::reversed(parent.start, items)
    } else {
        crate::list_markers::Numbering::starting(parent.start)
    };
    let mut out = Vec::with_capacity(children.len());
    let mut siblings = children.into_iter();
    while let Some(mut pending) = next_child(
        &mut siblings,
        &mut numbering,
        inline_borders,
        fonts,
        refused_text,
        unfound,
    )? {
        populate(&mut pending, inline_borders, fonts, refused_text, unfound)?;
        out.push(pending.built);
    }
    Ok(out)
}

#[inline(never)]
#[must_use = "child measurements may fail"]
fn next_child(
    siblings: &mut std::vec::IntoIter<StyledNode>,
    numbering: &mut crate::list_markers::Numbering,
    inline_borders: &mut usize,
    fonts: Option<&crate::font::FontTable>,
    refused_text: &mut Vec<(&'static str, String)>,
    unfound: &mut Unfound,
) -> Result<Option<Box<Pending>>, crate::contracts::Error> {
    let Some(child) = siblings.next() else {
        return Ok(None);
    };
    let list = &child.style.list;
    let text = list
        .item
        .then(|| numbering.take(list.value))
        .and_then(|number| crate::list_markers::text(list.marker, number));
    let glyph = text.map(|text| {
        let authored_face = fonts.and_then(|fonts| {
            fonts.select_for_text(
                &child.style.font_families,
                child.style.font_weight,
                child.style.font_style,
                &text,
            )
        });
        let shape = crate::list_markers::shape(list.marker).filter(|_| authored_face.is_none());

        let text = if shape.is_some() {
            "\u{2022}".to_owned()
        } else {
            if authored_face.is_none() {
                unfound.note(&text, &child.style.font_families);
            }
            text
        };
        crate::contracts::MarkerGlyph {
            text,
            authored_face,
            shape,
        }
    });

    let marker = match &list.image {
        crate::contracts::ListImage::Url { href, base } if list.item => {
            Some(crate::contracts::BoxMarker {
                content: crate::contracts::MarkerContent::Pending {
                    request: crate::contracts::ImageRequest {
                        source: href.clone(),
                        alt: None,
                        width: None,
                        height: None,
                    },

                    base: base.clone(),
                    fallback: glyph,
                },
                placement: list.position,
            })
        }
        crate::contracts::ListImage::Url { .. } | crate::contracts::ListImage::None => {
            glyph.map(|glyph| crate::contracts::BoxMarker {
                content: crate::contracts::MarkerContent::Glyph(glyph),
                placement: list.position,
            })
        }
    };
    let mut pending = prepare(child, inline_borders, fonts, refused_text, unfound)?;
    pending.built.marker = marker;
    Ok(Some(pending))
}

fn column_gap_box(
    gap: crate::contracts::ColumnGap,
    font_size: crate::contracts::FontSize,
    normal: Spacing,
) -> Result<crate::contracts::ColumnGapBox, crate::contracts::Error> {
    if let Some(fraction) = gap.fraction() {
        return Ok(crate::contracts::ColumnGapBox::Percent(fraction));
    }

    let spacing = gap.length().unwrap_or(normal);
    Ok(crate::contracts::ColumnGapBox::Length(
        spacing.resolve(font_size)?,
    ))
}

fn table_declared_height(
    style: &crate::contracts::ComputedStyle,
    font_size: crate::contracts::FontSize,
) -> Result<Option<f32>, crate::contracts::Error> {
    if style.display != crate::contracts::Display::Table {
        return Ok(None);
    }
    let crate::contracts::Width::Fixed(spacing) = style.height else {
        return Ok(None);
    };
    Ok(Some(spacing.resolve(font_size)?.get()))
}

fn cell_declared_height(
    style: &crate::contracts::ComputedStyle,
    font_size: crate::contracts::FontSize,
) -> Result<Option<f32>, crate::contracts::Error> {
    if style.display != crate::contracts::Display::Cell {
        return Ok(None);
    }
    let crate::contracts::Width::Fixed(spacing) = style.height else {
        return Ok(None);
    };
    Ok(Some(spacing.resolve(font_size)?.get()))
}

fn block_minimum_height(
    style: &crate::contracts::ComputedStyle,
    font_size: crate::contracts::FontSize,
) -> Result<f32, crate::contracts::Error> {
    if style.outer_display() != crate::contracts::Display::Block {
        return Ok(0.0);
    }
    let points = |width: crate::contracts::Width| match width {
        crate::contracts::Width::Fixed(spacing) => spacing
            .resolve(font_size)
            .map(crate::contracts::Length::get),
        crate::contracts::Width::Auto | crate::contracts::Width::Percent(_) => Ok(0.0),
    };
    Ok(points(style.height)?.max(points(style.min_height)?))
}
