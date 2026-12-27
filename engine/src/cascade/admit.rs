use super::ComputedStyle;
use super::walk::{Walk, block_in_flow};

impl Walk<'_> {
    pub(super) fn admit_block_heights(
        &mut self,
        style: &mut crate::contracts::ComputedStyle,
        is_picture: bool,
        tag: Option<&str>,
        parent: crate::contracts::Display,
    ) {
        use crate::contracts::Width;

        if matches!(
            style.display,
            crate::contracts::Display::Flex | crate::contracts::Display::InlineFlex
        ) && style.flex_container.direction == crate::contracts::FlexDirection::Column
            && style.flex_container.wrap == crate::contracts::FlexWrap::Wrap
        {
            self.diagnostics
                .unsupported
                .record("flex-wrap: wrap on a column container (it does not wrap)");
        }
        let zero = |width: Width| matches!(width, Width::Fixed(spacing) if spacing == crate::contracts::Spacing::ZERO);
        if is_picture {
            if style.aspect_ratio.take().is_some() {
                self.diagnostics
                    .unsupported
                    .record("aspect-ratio on a picture");
            }

            let mut percent = false;
            for width in [
                &mut style.height,
                &mut style.min_height,
                &mut style.max_height,
            ] {
                if matches!(width, Width::Percent(_)) {
                    percent = true;
                    *width = Width::Auto;
                }
            }
            if percent {
                self.diagnostics
                    .translated
                    .record("a percentage height on a picture is treated as auto");
            }
            return;
        }
        if tag == Some("svg")
            && style.outer_display() != crate::contracts::Display::Block
            && style.height != Width::Auto
        {
            self.diagnostics.unsupported.record("height");
            style.height = Width::Auto;
        }
        self.admit_aspect_ratio(style, parent);
        if style.max_height != Width::Auto {
            self.diagnostics
                .unsupported
                .record("max-height on an element that is not a picture");
            style.max_height = Width::Auto;
        }
        if style.outer_display() != crate::contracts::Display::Block {
            if style.min_height != Width::Auto {
                if !zero(style.min_height) {
                    self.diagnostics
                        .unsupported
                        .record("min-height on an element that is not a block");
                }
                style.min_height = Width::Auto;
            }
            return;
        }
        if matches!(style.height, Width::Fixed(_)) {
            self.diagnostics.translated.record(
                "height on a block acts as a minimum height: content taller than it grows the box",
            );
        }
        for width in [&mut style.height, &mut style.min_height] {
            if matches!(width, Width::Percent(_)) {
                self.diagnostics
                    .translated
                    .record("a percentage height on a block is treated as auto");
                *width = Width::Auto;
            }
        }
    }

    fn admit_aspect_ratio(
        &mut self,
        style: &mut crate::contracts::ComputedStyle,
        parent: crate::contracts::Display,
    ) {
        let Some(ratio) = style.aspect_ratio.take() else {
            return;
        };
        if style.height != crate::contracts::Width::Auto {
            return;
        }
        if !super::walk::block_in_flow(style.display, parent) {
            self.diagnostics
                .unsupported
                .record("aspect-ratio on an element that is not a block in flow");
            return;
        }

        if style.min_width != crate::contracts::Width::Auto
            || style.max_width != crate::contracts::Width::Auto
        {
            self.diagnostics
                .unsupported
                .record("aspect-ratio on a block with a min-width or max-width");
            return;
        }
        let crate::contracts::Width::Fixed(width) = style.width else {
            self.diagnostics
                .unsupported
                .record("aspect-ratio on a block whose width is not a length");
            return;
        };
        match ratio.height_of(width) {
            Some(height) => style.height = crate::contracts::Width::Fixed(height),
            None => self
                .diagnostics
                .unsupported
                .record("aspect-ratio that gives a height beyond the length bound"),
        }
    }

    pub(super) fn admit_box_widths(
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
        let block_here = block_in_flow(style.outer_display(), parent);
        let admitted = self.policy.box_widths == BoxWidthRules::Admitted && block_here;
        if admitted {
            return;
        }
        let quirks = self.policy.box_widths == BoxWidthRules::Refused && block_here;
        let (min_named, max_named) = if quirks {
            (
                "min-width on a block box under the wkhtmltopdf profile",
                "max-width on a block box under the wkhtmltopdf profile",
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

    pub(super) fn admit_margins(
        &mut self,
        style: &mut ComputedStyle,
        parent: crate::contracts::Display,
        is_picture: bool,
    ) {
        use crate::contracts::{PageEdge, Spacing};

        let placed_as = if style.display == crate::contracts::Display::Table {
            crate::contracts::Display::Block
        } else {
            style.outer_display()
        };
        let block = block_in_flow(placed_as, parent) && !is_picture;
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
