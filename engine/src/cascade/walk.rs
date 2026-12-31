use super::specified::ImageLayer;
use super::{
    CascadePolicy, ComputedStyle, Diagnostics, NON_RENDERED, Node, NodeKind, SpacingEdges,
    SpecifiedDisplay, SpecifiedEdges, SpecifiedPaint, StyledNode, UNIMPLEMENTED_ATTRIBUTES, apply,
    css, hints, ordered_declarations, undrawn_meaning,
};

#[derive(Clone, Copy)]
struct FlowParent {
    display: crate::contracts::Display,
    columns: bool,
}

struct Pending {
    node: StyledNode,
    basis: ComputedStyle,
    flow: Option<FlowParent>,
}

pub(super) struct Walk<'a> {
    pub(super) rules: &'a [css::Rule],
    pub(super) diagnostics: &'a mut Diagnostics,
    colours: crate::contracts::Colours,
    pub(super) policy: CascadePolicy,
    link_refusals: &'a mut crate::contracts::LinkRefusals,
    fragment_table: &'a crate::fragments::FragmentTable,
    fragment_sources: &'a mut crate::fragments::FragmentSources,

    inside_svg: bool,
    inline_flow: Option<FlowParent>,

    pub(super) pending: Option<(std::rc::Rc<Node>, crate::selector::PseudoElement)>,

    pub(super) generated_bytes: usize,

    pub(super) in_generated: bool,

    root_established: bool,

    custom: super::custom::CustomState,

    pub(super) counters: super::counters::Counters,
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
            inline_flow: None,
            pending: None,
            generated_bytes: 0,
            in_generated: false,
            root_established: false,
            custom: super::custom::CustomState::new(),
            counters: super::counters::Counters::default(),
        }
    }

    pub(super) fn style_node(
        &mut self,
        node: &std::rc::Rc<Node>,
        inherited: &ComputedStyle,
        active_link: Option<crate::contracts::LinkTarget>,
    ) -> Option<StyledNode> {
        self.descend(node, inherited, active_link)
            .map(|pending| pending.node)
    }

    fn descend(
        &mut self,
        node: &std::rc::Rc<Node>,
        inherited: &ComputedStyle,
        active_link: Option<crate::contracts::LinkTarget>,
    ) -> Option<Box<Pending>> {
        let mut pending = self.prepare(node, inherited, active_link)?;
        if pending.node.graphic.is_none() {
            let outer = self.inside_svg;
            self.inside_svg = outer || node.tag() == Some("svg");
            let previous = self.inline_flow;
            self.inline_flow = pending.flow;
            pending.node.children =
                self.style_children(node, &pending.basis, pending.node.link.as_ref());
            self.inline_flow = previous;
            self.inside_svg = outer;
        }
        self.fade(&mut pending.node.style);
        Some(pending)
    }

    #[inline(never)]
    #[allow(
        clippy::too_many_lines,
        reason = "one initial-value list followed by one cascade; the list is a line per property"
    )]
    fn prepare(
        &mut self,
        node: &std::rc::Rc<Node>,
        inherited: &ComputedStyle,
        active_link: Option<crate::contracts::LinkTarget>,
    ) -> Option<Box<Pending>> {
        let mut style = ComputedStyle {
            font_size: inherited.font_size,

            border: crate::contracts::BorderEdges::default(),

            text_align: inherited.text_align,
            text_align_last: inherited.text_align_last,

            line_height: inherited.line_height,
            text_indent: inherited.text_indent,
            letter_spacing: inherited.letter_spacing,
            word_spacing: inherited.word_spacing,

            column_rule: None,
            rule_parts: None,
            outline: None,
            column_count: None,
            column_width: None,
            column_gap: crate::contracts::ColumnGap::normal(),

            colour: inherited.colour,

            surface: inherited.surface,
            surface_declared: false,
            paints: inherited.paints,
            backdrop_lost: inherited.backdrop_lost,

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
            tab_size: inherited.tab_size,
            underline_offset: inherited.underline_offset,

            custom: inherited.custom.clone(),
            overflow_wrap: inherited.overflow_wrap,
            word_break: inherited.word_break,

            text_transform: inherited.text_transform,

            visibility: inherited.visibility,

            opacity: crate::contracts::Opacity::ONE,
            fade: inherited.fade,
            drawn_surface: inherited.drawn_surface,
            max_width: crate::contracts::Width::Auto,
            min_width: crate::contracts::Width::Auto,
            min_height: crate::contracts::Width::Auto,
            aspect_ratio: None,

            text_shadow: inherited.text_shadow,

            caps: inherited.caps,
            quotes: inherited.quotes.clone(),
            counters: crate::contracts::CounterOps::default(),
            box_shadows: Vec::new(),
            shadows: Vec::new(),
            max_height: crate::contracts::Width::Auto,
            object_fit: crate::contracts::ObjectFit::Fill,
            object_position: crate::contracts::ObjectPosition::default(),
            border_radius: crate::contracts::RadiusSpec::SQUARE,

            table: crate::contracts::TableStyle {
                layout: crate::contracts::TableLayout::Auto,
                ..inherited.table
            },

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

        let (subject_node, subject) = match self.pending.take() {
            Some((origin, which)) => (origin, crate::selector::Subject::Pseudo(which)),
            None => (std::rc::Rc::clone(node), crate::selector::Subject::Element),
        };
        let ordered = ordered_declarations(
            &subject_node,
            self.rules,
            inline.as_ref(),
            &presentational,
            subject,
        );

        style.custom = super::custom::environment(
            &ordered,
            inherited.custom.as_ref(),
            &mut self.custom,
            self.diagnostics,
        );
        let mut properties = super::custom::prepare(
            &ordered,
            style.custom.as_ref(),
            &mut self.custom,
            self.diagnostics,
            self.policy.box_widths,
        );
        let root = !self.root_established && node.tag().is_some();
        super::specified::choose_size(
            &mut properties,
            &mut style,
            inherited,
            root,
            self.diagnostics,
        );

        if root {
            style.font_size = style.font_size.rooted_here();
            self.root_established = true;
        }
        for property in properties {
            let Some(property) = super::specified::settle(
                property,
                inherited.font_size,
                style.font_size,
                self.diagnostics,
            ) else {
                continue;
            };
            apply(
                property,
                &mut style,
                inherited,
                &mut borders,
                &mut paint,
                &mut display_state,
                &mut self.diagnostics.out_of_range,
            );
        }
        display_state.settle_grid(&mut style);

        let declared_foreground = paint.foreground.is_some();
        let (lines, vertical_align) = (paint.lines, paint.vertical_align);
        let (decoration_colour, decoration_thickness) =
            (paint.decoration_colour, paint.decoration_thickness);
        let decoration_style = paint.decoration_style;
        let declared_align = paint.declared_align;
        let flow = self.inline_flow.unwrap_or(FlowParent {
            display: inherited.display,
            columns: inherited.column_count.is_some() || inherited.column_width.is_some(),
        });

        if matches!(paint.image, Some(ImageLayer::Radial(_)))
            && (style.display != crate::contracts::Display::Block
                || self.in_band()
                || matches!(node.tag(), Some("html" | "body" | "img" | "svg"))
                || style.opacity != crate::contracts::Opacity::ONE
                || !inherited.fade.is_identity()
                || paint.translucent_foreground.is_some()
                || style.column_count.is_some()
                || style.column_width.is_some()
                || flow.columns
                || flow.display != crate::contracts::Display::Block)
        {
            paint.image = Some(ImageLayer::Refused(
                "radial-gradient outside an opaque ordinary block".into(),
            ));
        }
        if matches!(inherited.surface, crate::contracts::Surface::Radial(_))
            && (paint.translucent_foreground.is_some()
                || matches!(
                    paint.background,
                    Some(css::BackgroundValue::Translucent { .. })
                )
                || style.opacity != crate::contracts::Opacity::ONE)
        {
            self.diagnostics
                .translated
                .record("transparency over radial-gradient uses its outer colour");
        }
        let declared_surface = matches!(paint.image, Some(ImageLayer::Radial(_)))
            || matches!(
                paint.background,
                Some(css::BackgroundValue::Colour(_) | css::BackgroundValue::Translucent { .. })
            );
        let painted = paint.promote(
            inherited.surface,
            inherited.colour,
            inherited.paints,
            inherited.backdrop_lost,
            style.display,
            self.colours,
        );
        style.colour = painted.colour;
        style.surface = painted.surface;
        style.surface_declared = declared_surface && painted.refusal.is_none();
        style.paints = painted.paints;
        style.backdrop_lost = painted.backdrop_lost;

        let is_column = matches!(
            style.display,
            crate::contracts::Display::Column | crate::contracts::Display::ColumnGroup
        );
        if style.visibility == crate::contracts::Visibility::Collapse
            && inherited.visibility != crate::contracts::Visibility::Collapse
        {
            if is_column {
                self.diagnostics
                    .translated
                    .record("visibility: collapse on a column: its cells are still drawn");
            } else if matches!(
                style.display,
                crate::contracts::Display::Row | crate::contracts::Display::RowGroup
            ) {
                self.diagnostics.translated.record("visibility: collapse");
            }
        }
        let becomes_canvas = match node.tag() {
            Some("html") => true,
            Some("body") => matches!(inherited.surface, crate::contracts::Surface::Canvas),
            _ => false,
        };
        if !style.visibility.paints() && !becomes_canvas && !is_column {
            style.surface = inherited.surface;
            style.surface_declared = false;
        }
        if painted.ink_dropped {
            self.diagnostics.translated.record(
                "color: not applied where the background above was not painted and it would not read on the page",
            );
        }
        if let Some(what) = painted.refusal {
            self.diagnostics
                .translated
                .record(&paired_refusal(&what, declared_foreground));
        }
        style.border = borders.promote(style.font_size, style.colour);

        style.rule_parts = borders.rule.parts(style.font_size).ok();
        style.column_rule = match borders.rule.promote(style.font_size, style.colour) {
            Ok(Some(_)) if !style.visibility.paints() => None,
            Ok(Some(_)) if self.in_band() => {
                self.diagnostics
                    .unsupported
                    .record("column-rule in page furniture");
                None
            }
            Ok(rule) => rule,
            Err(_) => {
                self.diagnostics.out_of_range.record("column-rule-width");
                None
            }
        };
        style.outline = self.outline_of(&borders, &style);
        style.shadows = self.box_shadows_of(&style);

        if let Ok(length) = style.text_indent.resolve(style.font_size) {
            style.text_indent = crate::contracts::Spacing::points(length.get());
        }
        let tracking = self.settle_tracking(&mut style);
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
        let is_block = style.outer_display() == crate::contracts::Display::Block;

        let picture_tag = matches!(node.tag(), Some("img" | "svg"));
        match style.height {
            crate::contracts::Width::Auto => {}
            crate::contracts::Width::Fixed(_) | crate::contracts::Width::Percent(_)
                if picture_tag => {}
            crate::contracts::Width::Fixed(_) if is_block => {}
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
        let own_step =
            self.settle_fade(&mut style, inherited, node.tag(), is_column, becomes_canvas);

        let line_style = super::underline::line_style(
            &mut style,
            decoration_colour,
            decoration_thickness,
            decoration_style,
            &mut self.diagnostics.translated,
        );
        style.marks = inherited.marks.of_child(
            lines,
            line_style,
            painted.highlight,
            vertical_align,
            style.display,
            inherited.font_size,
            style.font_size,
            style.line_height,
            style.visibility.paints(),
            tracking,
            style.fade,
            own_step,
        );

        style.marks.shadow = self.resolve_text_shadow(&style);

        let display_state = super::contents::settle(display_state, node.tag(), self.diagnostics);
        if !display_state.is_hidden()
            && is_table
            && style.table.layout == crate::contracts::TableLayout::Fixed
            && matches!(style.width, crate::contracts::Width::Auto)
        {
            self.diagnostics
                .translated
                .record("table-layout: fixed with an auto width uses the automatic layout");
        }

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
        style.list = super::list_facts::list_of(
            node,
            style.list.marker,
            style.list.position,
            image,
            display_state,
        );

        let link = self.admitted_link(node, active_link);

        let image = hints::read_image_request(node);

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
            NodeKind::Text(contents)
                if std::iter::successors(node.parent_node(), |parent| parent.parent_node())
                    .any(|parent| {
                        parent.tag() == Some("bdi")
                            || parent
                                .attr("dir")
                                .is_some_and(|value| value.eq_ignore_ascii_case("auto"))
                    }) =>
            {
                Some(super::soft_hyphen::dropped(contents.borrow().clone()))
            }
            NodeKind::Text(contents) => Some(super::soft_hyphen::dropped(contents.take())),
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
        self.admit_block_heights(&mut style, is_picture, node.tag(), flow.display);
        self.admit_box_widths(&mut style, flow.display, is_picture);
        self.admit_margins(&mut style, flow.display, is_picture);

        if !self.in_generated {
            self.apply_counters(&style.counters);
        }
        let basis = super::contents::basis(&style, inherited, display_state);

        let flow = (style.display == crate::contracts::Display::Inline
            && !is_picture
            && node.tag() != Some("br"))
        .then_some(flow);
        let anchor = self
            .fragment_table
            .anchor_of(crate::fragments::ElementKey::new(
                std::rc::Rc::as_ptr(node).addr(),
            ));

        Some(Box::new(Pending {
            basis,
            flow,
            node: StyledNode {
                tag,
                text,
                style,
                image,
                graphic,
                link,
                anchor,
                span,
                contents: matches!(display_state, SpecifiedDisplay::Contents),
                children: Vec::new(),
            },
        }))
    }

    #[inline(never)]
    fn fade(&mut self, style: &mut ComputedStyle) {
        if !style.fade.is_identity() {
            self.diagnostics.translated.record(
                "opacity: colours are blended with what is behind the element, so overlapping parts of one faded element do not show through each other",
            );
            let declared = style.surface;
            let in_band = self.in_band();
            style.apply_fade();

            if in_band {
                style.surface = declared;
            }
        }
    }

    fn outline_of(
        &mut self,
        borders: &super::specified::SpecifiedEdges,
        style: &ComputedStyle,
    ) -> Option<crate::contracts::BoxOutline> {
        use crate::contracts::Display;
        let outline = match borders.outline.promote_outline(
            borders.outline_offset,
            style.font_size,
            style.colour,
        ) {
            Ok(Some(outline)) => outline,
            Ok(None) => return None,
            Err(_) => {
                self.diagnostics.out_of_range.record("outline-width");
                return None;
            }
        };
        if !style.visibility.paints() {
            return None;
        }
        let unsupported = match style.display {
            Display::Block
            | Display::Flex
            | Display::InlineFlex
            | Display::InlineBlock
            | Display::Table => None,
            Display::Inline => Some("outline on an inline element"),
            Display::RowGroup | Display::Row => Some("outline on a table row or row group"),
            Display::Cell => Some("outline on a table cell"),
            Display::ColumnGroup | Display::Column => Some("outline on a table column"),
        };
        if let Some(what) = unsupported {
            self.diagnostics.unsupported.record(what);
            return None;
        }
        if self.in_band() {
            self.diagnostics
                .unsupported
                .record("outline in page furniture");
            return None;
        }
        Some(outline)
    }

    pub(super) fn in_band(&self) -> bool {
        self.policy.links == crate::contracts::LinkPolicy::FurnitureUnavailable
    }

    fn settle_fade(
        &mut self,
        style: &mut ComputedStyle,
        inherited: &ComputedStyle,
        tag: Option<&str>,
        is_column: bool,
        becomes_canvas: bool,
    ) -> crate::contracts::Fade {
        use crate::contracts::{Fade, Opacity, Surface};
        if is_column && style.opacity != Opacity::ONE {
            self.diagnostics
                .unsupported
                .record("opacity on a table column");
            style.opacity = Opacity::ONE;
        }
        let in_band = self.in_band();
        let draws_surface = style.surface_declared && !in_band;
        let canvas_body = tag == Some("body") && becomes_canvas;
        let surface_fade = if canvas_body {
            inherited.fade
        } else {
            Fade::IDENTITY
        };
        let behind = if canvas_body && draws_surface {
            surface_fade.ink(style.surface.colour_or_canvas())
        } else {
            match inherited.marks.highlight {
                Some(highlight) if style.display == crate::contracts::Display::Inline => highlight,
                Some(_) | None => inherited.drawn_surface.colour_or_canvas(),
            }
        };
        style.fade = inherited.fade.then(style.opacity, behind);

        let step = Fade::IDENTITY.then(style.opacity, behind);
        style.drawn_surface = match style.surface {
            Surface::Colour(colour) if draws_surface => {
                let fade = if canvas_body {
                    surface_fade
                } else {
                    style.fade
                };
                Surface::Colour(fade.ink(colour))
            }
            Surface::Radial(_) => style.surface,
            Surface::Colour(_) | Surface::Canvas => inherited.drawn_surface,
        };
        step
    }

    fn resolve_text_shadow(
        &mut self,
        style: &ComputedStyle,
    ) -> Option<crate::contracts::TextShadow> {
        let spec = style.text_shadow?;
        let (Ok(dx), Ok(dy)) = (
            spec.dx.resolve(style.font_size),
            spec.dy.resolve(style.font_size),
        ) else {
            self.diagnostics
                .translated
                .record("text-shadow: an offset could not be resolved; no shadow is drawn");
            return None;
        };
        let colour = match spec.ink {
            crate::contracts::ShadowInk::Current => style.colour,
            crate::contracts::ShadowInk::Opaque(rgb) => rgb,
            crate::contracts::ShadowInk::Translucent { colour, alpha } => {
                colour.over(alpha, style.drawn_surface)
            }
        };
        Some(crate::contracts::TextShadow {
            dx: dx.get(),
            dy: dy.get(),
            colour: style.fade.ink(colour),
        })
    }

    fn settle_tracking(&mut self, style: &mut ComputedStyle) -> crate::contracts::Tracking {
        let mut points = [0.0_f32; 2];
        for (slot, (name, spacing)) in points.iter_mut().zip([
            ("letter-spacing", style.letter_spacing),
            ("word-spacing", style.word_spacing),
        ]) {
            let (limited, changed) = match spacing.resolve(style.font_size) {
                Ok(length) => crate::contracts::Tracking::limit(length.get(), style.font_size),
                Err(_) => (0.0, true),
            };
            if changed {
                self.diagnostics.translated.record(&format!(
                    "{name}: limited to between -0.1em and 10em of the font size"
                ));
            }
            *slot = limited;
        }
        let [letter, word] = points;
        style.letter_spacing = crate::contracts::Spacing::points(letter);
        style.word_spacing = crate::contracts::Spacing::points(word);
        crate::contracts::Tracking::try_new(letter, word).unwrap_or_default()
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
                    && crate::selector::match_specificity(
                        &rule.selectors,
                        node,
                        crate::selector::Subject::Element,
                    )
                    .is_some()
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
        let mark = self.counters.enter();
        let mut styled = Vec::new();
        self.pseudo(
            node,
            crate::selector::PseudoElement::Before,
            style,
            link,
            &mut styled,
        );
        for child in node.children.borrow().iter() {
            if !child.tag().is_some_and(|tag| NON_RENDERED.contains(&tag))
                && let Some(pending) = self.descend(child, style, link.cloned())
            {
                Self::append_child(&mut styled, pending);
            }
        }
        self.pseudo(
            node,
            crate::selector::PseudoElement::After,
            style,
            link,
            &mut styled,
        );
        self.counters.leave(mark);

        styled
            .into_iter()
            .flat_map(super::contents::replaced)
            .collect()
    }

    #[inline(never)]
    fn append_child(styled: &mut Vec<StyledNode>, pending: Box<Pending>) {
        styled.extend(super::small_caps::split(pending.node));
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

pub(super) fn block_in_flow(
    display: crate::contracts::Display,
    parent: crate::contracts::Display,
) -> bool {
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
        if is_image && matches!(*name, "width" | "height") && hints::honoured_hint(node, name) {
            continue;
        }

        if *name == "colspan" && matches!(node.tag(), Some("td" | "th")) {
            continue;
        }

        if hint_rules == crate::contracts::PresentationalHintRules::Admitted
            && hints::honours(node, name, widths)
        {
            if let Some(said) = hints::drawn_differently(node, name) {
                diagnostics.translated.record(said);
            }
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

fn paired_refusal(what: &str, declared_foreground: bool) -> String {
    if declared_foreground {
        format!("{what}; the element's own colours were not applied")
    } else {
        format!("{what}; it was not painted")
    }
}
