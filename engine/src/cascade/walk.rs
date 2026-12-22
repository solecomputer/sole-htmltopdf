use super::{
    CascadePolicy, ComputedStyle, Diagnostics, NON_RENDERED, Node, NodeKind, SpacingEdges,
    SpecifiedDisplay, SpecifiedEdges, SpecifiedPaint, StyledNode, UNIMPLEMENTED_ATTRIBUTES, apply,
    css, hints, ordered_declarations, undrawn_meaning,
};

pub(super) struct Walk<'a> {
    rules: &'a [css::Rule],
    diagnostics: &'a mut Diagnostics,
    colours: crate::contracts::Colours,
    policy: CascadePolicy,
    link_refusals: &'a mut crate::contracts::LinkRefusals,
    fragment_table: &'a crate::fragments::FragmentTable,
    fragment_sources: &'a mut crate::fragments::FragmentSources,

    inside_svg: bool,
}

impl<'a> Walk<'a> {
    pub(super) fn new(
        rules: &'a [css::Rule],
        diagnostics: &'a mut Diagnostics,
        colours: crate::contracts::Colours,
        policy: CascadePolicy,
        link_refusals: &'a mut crate::contracts::LinkRefusals,
        fragment_table: &'a crate::fragments::FragmentTable,
        fragment_sources: &'a mut crate::fragments::FragmentSources,
    ) -> Self {
        Self {
            rules,
            diagnostics,
            colours,
            policy,
            link_refusals,
            fragment_table,
            fragment_sources,
            inside_svg: false,
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one initial-value list followed by one cascade; the list is a line per property"
    )]
    pub(super) fn style_node(
        &mut self,
        node: &std::rc::Rc<Node>,
        inherited: &ComputedStyle,
        active_link: Option<crate::contracts::LinkTarget>,
    ) -> Option<StyledNode> {
        let mut style = ComputedStyle {
            font_size: inherited.font_size,

            border: crate::contracts::BorderEdges::default(),

            text_align: inherited.text_align,

            line_height: inherited.line_height,

            column_count: None,
            column_width: None,
            column_gap: crate::contracts::ColumnGap::normal(),

            colour: inherited.colour,

            surface: inherited.surface,
            paints: inherited.paints,

            font_family: inherited.font_family,
            font_families: inherited.font_families.clone(),
            font_weight: inherited.font_weight,
            font_style: inherited.font_style,

            margin: SpacingEdges::default(),

            auto_margins: crate::contracts::AutoMargins::default(),
            padding: SpacingEdges::default(),
            width: crate::contracts::Width::Auto,
            height: crate::contracts::Width::Auto,
            box_sizing: crate::contracts::BoxSizing::ContentBox,

            page_breaks: crate::contracts::PageBreaks {
                lines: inherited.page_breaks.lines,
                ..crate::contracts::PageBreaks::default()
            },

            list: crate::contracts::ListStyle {
                marker: inherited.list.marker,

                image: inherited.list.image.clone(),
                position: inherited.list.position,
                ..crate::contracts::ListStyle::default()
            },

            white_space: inherited.white_space,
            max_width: crate::contracts::Width::Auto,
            min_width: crate::contracts::Width::Auto,

            table: inherited.table,

            marks: crate::contracts::TextMarks::default(),

            display: crate::contracts::Display::Inline,
            flex_container: crate::contracts::FlexContainerStyle::default(),
            flex_item: crate::contracts::FlexItemStyle::default(),
        };
        let mut display_state = SpecifiedDisplay::Visible;

        let mut borders = SpecifiedEdges::default();
        let mut paint = SpecifiedPaint::default();

        let inline = node
            .attr("style")
            .map(|list| css::parse_declarations(&list, self.policy.box_widths));
        if let Some(parsed) = &inline {
            self.diagnostics.absorb(parsed);
        }

        let presentational = hints::for_element(
            node,
            self.policy.presentational_hints,
            self.policy.box_widths,
        );
        for declared in ordered_declarations(node, self.rules, inline.as_ref(), &presentational) {
            apply(
                declared.property.clone(),
                &mut style,
                inherited,
                &mut borders,
                &mut paint,
                &mut display_state,
                &mut self.diagnostics.out_of_range,
            );
        }

        let declared_foreground = paint.foreground.is_some();
        let (lines, vertical_align) = (paint.lines, paint.vertical_align);
        let (decoration_colour, decoration_thickness) =
            (paint.decoration_colour, paint.decoration_thickness);
        let decoration_style = paint.decoration_style;
        let declared_align = paint.declared_align;
        let painted = paint.promote(
            inherited.surface,
            inherited.colour,
            inherited.paints,
            style.display,
            self.colours,
        );
        style.colour = painted.colour;
        style.surface = painted.surface;
        style.paints = painted.paints;
        if let Some(what) = painted.refusal {
            self.diagnostics
                .translated
                .record(&paired_refusal(&what, declared_foreground));
        }
        style.border = borders.promote(style.font_size, style.colour);
        let (cell_align, refused) =
            super::cells::align(declared_align, inherited.table.cell_align, style.display);
        style.table.cell_align = cell_align;
        if let Some(what) = refused {
            self.diagnostics.unsupported.record(what);
        }
        self.refuse_unapplied_percent_column_gap(&mut style);

        let is_cell = style.display == crate::contracts::Display::Cell;
        let is_table = style.display == crate::contracts::Display::Table;
        let table_admitted =
            is_table && self.policy.table_height == crate::contracts::TableHeightRules::Admitted;
        match style.height {
            crate::contracts::Width::Auto => {}
            crate::contracts::Width::Fixed(_) if is_cell => {}
            crate::contracts::Width::Fixed(_) if table_admitted => {}
            crate::contracts::Width::Percent(_) if is_cell => {
                self.diagnostics
                    .translated
                    .record("a percentage height on a table cell is treated as auto");
            }
            crate::contracts::Width::Percent(_) if table_admitted => {
                self.diagnostics
                    .translated
                    .record("a percentage height on a table is treated as auto");
                style.height = crate::contracts::Width::Auto;
            }
            crate::contracts::Width::Fixed(_) | crate::contracts::Width::Percent(_) => {
                self.diagnostics.unsupported.record("height");
                if is_table {
                    style.height = crate::contracts::Width::Auto;
                }
            }
        }

        let line_style = crate::contracts::LineStyle {
            colour: decoration_colour.map_or(style.colour, |colour| colour.resolve(style.colour)),
            thickness: match decoration_thickness {
                None | Some(crate::css::DecorationThickness::Auto) => None,
                Some(crate::css::DecorationThickness::Length(spacing)) => {
                    if let Ok(length) = spacing.resolve(style.font_size) {
                        Some(length)
                    } else {
                        self.diagnostics.translated.record(
                            "text-decoration-thickness: the length could not be resolved; the default thickness is drawn",
                        );
                        None
                    }
                }
            },
            style: decoration_style,
        };
        style.marks = inherited.marks.of_child(
            lines,
            line_style,
            painted.highlight,
            vertical_align,
            style.display,
            inherited.font_size,
        );

        if display_state.is_hidden() {
            return None;
        }

        let parent = inherited.display;
        let in_its_place = match style.display {
            crate::contracts::Display::Column => matches!(
                parent,
                crate::contracts::Display::Table | crate::contracts::Display::ColumnGroup
            ),
            crate::contracts::Display::ColumnGroup => {
                matches!(parent, crate::contracts::Display::Table)
            }
            crate::contracts::Display::Block
            | crate::contracts::Display::Inline
            | crate::contracts::Display::Flex
            | crate::contracts::Display::InlineFlex
            | crate::contracts::Display::InlineBlock
            | crate::contracts::Display::Table
            | crate::contracts::Display::RowGroup
            | crate::contracts::Display::Row
            | crate::contracts::Display::Cell => true,
        };
        if !in_its_place {
            style.display = crate::contracts::Display::Block;
            self.diagnostics
                .translated
                .record("a column element outside a table is drawn as an ordinary block");
        }

        let span = match style.display {
            crate::contracts::Display::Column | crate::contracts::Display::ColumnGroup => {
                self.column_properties(node, &style)
            }
            crate::contracts::Display::Block
            | crate::contracts::Display::Inline
            | crate::contracts::Display::Flex
            | crate::contracts::Display::InlineFlex
            | crate::contracts::Display::InlineBlock
            | crate::contracts::Display::Table
            | crate::contracts::Display::RowGroup
            | crate::contracts::Display::Row => crate::contracts::ColumnSpan::ONE,
            crate::contracts::Display::Cell => self.cell_span(node),
        };

        let image = std::mem::take(&mut style.list.image);
        style.list = list_of(
            node,
            style.list.marker,
            style.list.position,
            image,
            display_state,
        );

        let link = self.admitted_link(node, active_link);

        let image = read_image_request(node);

        let graphic = self.drawn_svg(node, style.colour);
        report_markup_not_drawn(
            node,
            image.is_some(),
            graphic.is_some(),
            self.policy.presentational_hints,
            self.policy.box_widths,
            self.diagnostics,
        );

        let tag = node.tag().map(str::to_owned);
        let text = match &node.kind {
            NodeKind::Text(contents) => Some(contents.take()),
            NodeKind::Document
            | NodeKind::Doctype { .. }
            | NodeKind::Element { .. }
            | NodeKind::Comment => None,
        };

        if style.display == crate::contracts::Display::Inline {
            let spacing_declared = |edges: &SpacingEdges| {
                [edges.left, edges.right, edges.top, edges.bottom]
                    .iter()
                    .any(|side| *side != crate::contracts::Spacing::ZERO)
            };
            if spacing_declared(&style.margin) {
                self.diagnostics
                    .unsupported
                    .record("margin on an inline element");
            }
            if spacing_declared(&style.padding) {
                self.diagnostics
                    .unsupported
                    .record("padding on an inline element");
            }
        }

        let is_picture = image.is_some() || graphic.is_some();
        self.admit_box_widths(&mut style, inherited.display, is_picture);
        self.admit_margins(&mut style, inherited.display, is_picture);

        let children = if graphic.is_some() {
            Vec::new()
        } else {
            let outer = self.inside_svg;
            self.inside_svg = outer || node.tag() == Some("svg");
            let children = self.style_children(node, &style, link.as_ref());
            self.inside_svg = outer;
            children
        };
        let anchor = self
            .fragment_table
            .anchor_of(crate::fragments::ElementKey::new(
                std::rc::Rc::as_ptr(node).addr(),
            ));

        Some(StyledNode {
            tag,
            text,
            style,
            image,
            graphic,
            link,
            anchor,
            span,
            children,
        })
    }

    fn admit_box_widths(
        &mut self,
        style: &mut ComputedStyle,
        parent: crate::contracts::Display,
        is_picture: bool,
    ) {
        use crate::contracts::{BoxWidthRules, Width};
        if is_picture {
            if style.min_width != Width::Auto {
                self.diagnostics
                    .unsupported
                    .record("min-width on an image or a drawn svg");
                style.min_width = Width::Auto;
            }
            return;
        }
        let block_here = block_in_flow(style.display, parent);
        let admitted = self.policy.box_widths == BoxWidthRules::Admitted && block_here;
        if admitted {
            return;
        }
        let quirks = self.policy.box_widths == BoxWidthRules::Refused && block_here;
        let (min_named, max_named) = if quirks {
            (
                "min-width on a block box under --quirks",
                "max-width on a block box under --quirks",
            )
        } else {
            (
                "min-width on an element that is not a block box (flex items and containers, table parts and inline boxes do not take it yet)",
                "max-width on an element that is not a block box (flex items and containers, table parts and inline boxes do not take it yet)",
            )
        };
        if style.min_width != Width::Auto {
            self.diagnostics.unsupported.record(min_named);
            style.min_width = Width::Auto;
        }
        if style.max_width != Width::Auto {
            self.diagnostics.unsupported.record(max_named);
            style.max_width = Width::Auto;
        }
    }

    fn admit_margins(
        &mut self,
        style: &mut ComputedStyle,
        parent: crate::contracts::Display,
        is_picture: bool,
    ) {
        use crate::contracts::{PageEdge, Spacing};
        let block = block_in_flow(style.display, parent) && !is_picture;
        for edge in [
            PageEdge::Top,
            PageEdge::Right,
            PageEdge::Bottom,
            PageEdge::Left,
        ] {
            if !style.auto_margins.get(edge) {
                continue;
            }
            let horizontal = matches!(edge, PageEdge::Left | PageEdge::Right);
            if block && horizontal {
                style.margin.set(edge, Spacing::ZERO);
                continue;
            }
            if block {
                style.margin.set(edge, Spacing::ZERO);
                style.auto_margins.set(edge, false);
                continue;
            }
            let why = if is_picture {
                "on an image or a drawn svg"
            } else {
                "on an element that is not a block box (flex items and containers, table parts and inline boxes do not take it yet)"
            };
            self.diagnostics
                .unsupported
                .record(&format!("{}: auto {why}", side_name(edge)));
            style.auto_margins.set(edge, false);
        }
    }

    fn refuse_unapplied_percent_column_gap(&mut self, style: &mut ComputedStyle) {
        if !matches!(
            style.column_gap.value(),
            crate::contracts::GapValue::Percent(_)
        ) {
            return;
        }
        let applied = self.policy.column_gaps == crate::contracts::PercentColumnGaps::Admitted
            && match style.display {
                crate::contracts::Display::Flex => {
                    style.flex_container.direction == crate::contracts::FlexDirection::Row
                }

                crate::contracts::Display::Block => {
                    style.column_width.is_some()
                        || style.column_count.is_some_and(|count| count >= 2)
                }

                crate::contracts::Display::InlineFlex
                | crate::contracts::Display::InlineBlock
                | crate::contracts::Display::Inline
                | crate::contracts::Display::Table
                | crate::contracts::Display::RowGroup
                | crate::contracts::Display::Row
                | crate::contracts::Display::Cell
                | crate::contracts::Display::ColumnGroup
                | crate::contracts::Display::Column => false,
            };
        if !applied {
            style.column_gap = crate::contracts::ColumnGap::normal();
            self.diagnostics
                .unsupported
                .record("column-gap: percentage");
        }
    }

    fn column_properties(
        &mut self,
        node: &std::rc::Rc<Node>,
        style: &ComputedStyle,
    ) -> crate::contracts::ColumnSpan {
        if style.width != crate::contracts::Width::Auto {
            self.diagnostics
                .unsupported
                .record("width on a column (column widths are not built)");
        }
        if style.border.any() {
            self.diagnostics.unsupported.record("border on a column");
        }
        read_span(node, COLUMN_WORDING, self.diagnostics)
    }

    fn cell_span(&mut self, node: &std::rc::Rc<Node>) -> crate::contracts::ColumnSpan {
        if !matches!(node.tag(), Some("td" | "th")) {
            return crate::contracts::ColumnSpan::ONE;
        }
        read_span(node, CELL_WORDING, self.diagnostics)
    }

    fn drawn_svg(
        &mut self,
        node: &std::rc::Rc<Node>,
        current: crate::contracts::Rgb,
    ) -> Option<std::sync::Arc<crate::contracts::VectorGraphic>> {
        if self.policy.svg != crate::contracts::SvgDrawing::Drawn
            || node.tag() != Some("svg")
            || self.inside_svg
        {
            return None;
        }

        if names_an_id_below(node) {
            return None;
        }

        let drawn = crate::svg::graphic(node, current).ok()?;

        if self.styles_drawing_within(node, false) || self.styles_drawing_above(node) {
            return None;
        }
        for note in drawn.unmet {
            match note {
                crate::svg::UnmetPresentation::DashedStrokeDrawnSolid => {
                    self.diagnostics
                        .translated
                        .record("a dashed stroke drawn solid");
                }
                crate::svg::UnmetPresentation::UrlPaintNotPainted => {
                    self.diagnostics.presentation.record("a paint from a url");
                }
            }
        }
        Some(std::sync::Arc::new(drawn.graphic))
    }

    fn styles_drawing_here(&self, node: &std::rc::Rc<Node>, below_root: bool) -> bool {
        let inline = node.attr("style").is_some_and(|style| {
            css::parse_declarations(&style, self.policy.box_widths)
                .names
                .iter()
                .any(|name| crate::svg::names_the_drawing(name, below_root))
        });
        inline
            || self.rules.iter().any(|rule| {
                rule.origin != css::Origin::UserAgent
                    && rule
                        .names
                        .iter()
                        .any(|name| crate::svg::names_the_drawing(name, below_root))
                    && crate::selector::match_specificity(&rule.selectors, node).is_some()
            })
    }

    fn styles_drawing_within(&self, node: &std::rc::Rc<Node>, below_root: bool) -> bool {
        self.styles_drawing_here(node, below_root)
            || node
                .children
                .borrow()
                .iter()
                .any(|child| self.styles_drawing_within(child, true))
    }

    fn styles_drawing_above(&self, node: &std::rc::Rc<Node>) -> bool {
        let mut above = node.parent_node();
        while let Some(ancestor) = above {
            if self.styles_drawing_here(&ancestor, false) {
                return true;
            }
            above = ancestor.parent_node();
        }
        false
    }

    fn style_children(
        &mut self,
        node: &std::rc::Rc<Node>,
        style: &ComputedStyle,
        link: Option<&crate::contracts::LinkTarget>,
    ) -> Vec<StyledNode> {
        node.children
            .borrow()
            .iter()
            .filter(|child| !child.tag().is_some_and(|tag| NON_RENDERED.contains(&tag)))
            .filter_map(|child| self.style_node(child, style, link.cloned()))
            .collect()
    }

    fn admitted_link(
        &mut self,
        node: &std::rc::Rc<Node>,
        active: Option<crate::contracts::LinkTarget>,
    ) -> Option<crate::contracts::LinkTarget> {
        if active.is_some() || node.tag() != Some("a") {
            return active;
        }
        let href = node.attr("href")?;
        match crate::contracts::read_href(&href) {
            crate::contracts::HrefReading::Fragment(text) => self.admit_fragment(text),
            crate::contracts::HrefReading::Oversized | crate::contracts::HrefReading::Other => {
                crate::contracts::LinkTarget::validate(&href, self.policy.links, self.link_refusals)
            }
        }
    }

    fn admit_fragment(&mut self, text: &str) -> Option<crate::contracts::LinkTarget> {
        match self.policy.links {
            crate::contracts::LinkPolicy::FurnitureUnavailable => {
                self.fragment_sources.refuse_furniture();
                None
            }
            crate::contracts::LinkPolicy::External if !self.fragment_table.fragments_allowed() => {
                self.fragment_sources.refuse_relative();
                None
            }
            crate::contracts::LinkPolicy::External => {
                let target = self.fragment_table.target(text);
                let id = self.fragment_sources.admit(target);
                Some(crate::contracts::LinkTarget::Fragment(id))
            }
        }
    }
}

fn list_of(
    node: &std::rc::Rc<Node>,
    marker: crate::contracts::ListStyleType,
    position: crate::contracts::ListPosition,
    image: crate::contracts::ListImage,
    display: SpecifiedDisplay,
) -> crate::contracts::ListStyle {
    let number = |tag: &str, name: &str| {
        (node.tag() == Some(tag))
            .then(|| node.attr(name))
            .flatten()
            .and_then(|raw| crate::list_markers::html_integer(&raw))
    };
    crate::contracts::ListStyle {
        marker,
        image,
        position,
        item: matches!(display, SpecifiedDisplay::ListItem) && node.tag().is_some(),
        start: number("ol", "start"),
        value: number("li", "value"),
        reversed: node.tag() == Some("ol") && node.attr("reversed").is_some(),
    }
}

fn block_in_flow(display: crate::contracts::Display, parent: crate::contracts::Display) -> bool {
    use crate::contracts::Display;
    display == Display::Block
        && !matches!(
            parent,
            Display::Flex
                | Display::InlineFlex
                | Display::Inline
                | Display::Table
                | Display::RowGroup
                | Display::Row
                | Display::ColumnGroup
                | Display::Column
        )
}

const fn side_name(edge: crate::contracts::PageEdge) -> &'static str {
    use crate::contracts::PageEdge;
    match edge {
        PageEdge::Top => "margin-top",
        PageEdge::Right => "margin-right",
        PageEdge::Bottom => "margin-bottom",
        PageEdge::Left => "margin-left",
    }
}

fn report_list_attributes(node: &std::rc::Rc<Node>, diagnostics: &mut Diagnostics) {
    let Some(tag @ ("ol" | "ul" | "li")) = node.tag() else {
        return;
    };
    let Some(kind) = node.attr("type") else {
        return;
    };
    let numbered = matches!(&*kind, "1" | "a" | "A" | "i" | "I");
    let bulleted = ["none", "disc", "circle", "square"]
        .iter()
        .any(|name| kind.eq_ignore_ascii_case(name));
    let known = match tag {
        "ol" => numbered,
        "ul" => bulleted,
        _ => numbered || bulleted,
    };
    if !known {
        diagnostics.html_attributes.record("type");
    }
}

fn report_markup_not_drawn(
    node: &std::rc::Rc<Node>,
    is_image: bool,
    drawn: bool,
    hint_rules: crate::contracts::PresentationalHintRules,
    widths: crate::contracts::BoxWidthRules,
    diagnostics: &mut Diagnostics,
) {
    if drawn {
        return;
    }
    report_unimplemented_attributes(node, is_image, hint_rules, widths, diagnostics);
    report_undrawn_element(node, diagnostics);
    report_list_attributes(node, diagnostics);
}

fn report_unimplemented_attributes(
    node: &std::rc::Rc<Node>,
    is_image: bool,
    hint_rules: crate::contracts::PresentationalHintRules,
    widths: crate::contracts::BoxWidthRules,
    diagnostics: &mut Diagnostics,
) {
    for name in UNIMPLEMENTED_ATTRIBUTES {
        if is_image && matches!(*name, "width" | "height") && honoured_hint(node, name) {
            continue;
        }

        if *name == "colspan" && matches!(node.tag(), Some("td" | "th")) {
            continue;
        }

        if hint_rules == crate::contracts::PresentationalHintRules::Admitted
            && hints::honours(node, name, widths)
        {
            continue;
        }
        if node.attr(name).is_some() {
            diagnostics.html_attributes.record(name);
        }
    }
}

fn names_an_id_below(node: &Node) -> bool {
    node.children
        .borrow()
        .iter()
        .any(|child| child.attr("id").is_some() || names_an_id_below(child))
}

fn report_undrawn_element(node: &std::rc::Rc<Node>, diagnostics: &mut Diagnostics) {
    let Some(tag) = node.tag() else {
        return;
    };

    if tag == "svg" {
        diagnostics.presentation.record("<svg> graphics");
        return;
    }
    let input_type = node.attr("type");
    if let Some(meaning) = undrawn_meaning(tag, input_type.as_deref()) {
        diagnostics
            .presentation
            .record(&format!("<{tag}> {meaning}"));
    }
}

#[derive(Clone, Copy)]
struct SpanWording {
    attribute: &'static str,
    owner: &'static str,
}

const COLUMN_WORDING: SpanWording = SpanWording {
    attribute: "span",
    owner: "column",
};

const CELL_WORDING: SpanWording = SpanWording {
    attribute: "colspan",
    owner: "cell",
};

fn read_span(
    node: &std::rc::Rc<Node>,
    wording: SpanWording,
    diagnostics: &mut Diagnostics,
) -> crate::contracts::ColumnSpan {
    let one = crate::contracts::ColumnSpan::ONE;
    let max = crate::contracts::ColumnSpan::MAX;
    let Some(raw) = node.attr(wording.attribute) else {
        return one;
    };
    let digits = raw.trim();
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        diagnostics.translated.record(&format!(
            "a {}'s {} that is not a positive whole number is treated as 1",
            wording.owner, wording.attribute
        ));
        return one;
    }
    match digits.parse::<usize>() {
        Ok(0) => {
            diagnostics.translated.record(&format!(
                "a {}'s {} that is not a positive whole number is treated as 1",
                wording.owner, wording.attribute
            ));
            one
        }
        Ok(count) if count <= max => crate::contracts::ColumnSpan::clamped(count),

        Ok(_) | Err(_) => {
            diagnostics.translated.record(&format!(
                "a {}'s {} above {max} is treated as {max}",
                wording.owner, wording.attribute
            ));
            crate::contracts::ColumnSpan::clamped(max)
        }
    }
}

fn honoured_hint(node: &std::rc::Rc<Node>, name: &str) -> bool {
    node.attr(name).is_none_or(|raw| parse_hint(&raw).is_some())
}

fn parse_hint(raw: &str) -> Option<f32> {
    let digits = raw.trim();
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    digits.parse::<u16>().ok().map(f32::from)
}

fn read_image_request(node: &crate::dom::Node) -> Option<crate::contracts::ImageRequest> {
    if node.tag().is_none_or(|tag| tag != "img") {
        return None;
    }
    let hint = |name: &str| -> Option<f32> { parse_hint(&node.attr(name)?) };
    Some(crate::contracts::ImageRequest {
        source: node.attr("src").unwrap_or_default(),
        alt: node.attr("alt"),
        width: hint("width"),
        height: hint("height"),
    })
}

fn paired_refusal(what: &str, declared_foreground: bool) -> String {
    if declared_foreground {
        format!("{what}; the element's own colours were not applied")
    } else {
        format!("{what}; it was not painted")
    }
}
