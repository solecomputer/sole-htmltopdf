use super::css::{ContentPart, ContentValue, Property};
use super::walk::Walk;
use super::{ComputedStyle, Node, StyledNode, ordered_declarations};
use crate::contracts::Quotes;
use crate::selector::{PseudoElement, Subject};

const MAX_TEXT_BYTES: usize = 64 * 1024;

const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;

const NO_CONTENT_BOX: &[&str] = &[
    "area", "audio", "base", "br", "canvas", "col", "embed", "hr", "iframe", "img", "input",
    "link", "meta", "meter", "object", "param", "progress", "select", "source", "svg", "textarea",
    "track", "video", "wbr",
];

pub(super) fn defers(declarations: &[&super::Declared], named: impl Fn(&str) -> bool) -> bool {
    declarations.iter().any(|declared| {
        matches!(&declared.property, Property::Deferred(held) if named(&held.name))
            || matches!(&declared.property, Property::Math(math) if named(math.name()))
    })
}

impl Walk<'_> {
    #[inline(never)]
    pub(super) fn pseudo(
        &mut self,
        node: &std::rc::Rc<Node>,
        which: crate::selector::PseudoElement,
        style: &ComputedStyle,
        link: Option<&crate::contracts::LinkTarget>,
        styled: &mut Vec<StyledNode>,
    ) {
        styled.extend(self.generated(node, which, style, link));
    }

    fn generated(
        &mut self,
        origin: &std::rc::Rc<Node>,
        which: PseudoElement,
        origin_style: &ComputedStyle,
        link: Option<&crate::contracts::LinkTarget>,
    ) -> Option<StyledNode> {
        let tag = origin.tag()?;

        if self.in_generated {
            return None;
        }
        let declarations =
            ordered_declarations(origin, self.rules, None, &[], Subject::Pseudo(which));

        if defers(&declarations, |name| name == "content") {
            self.diagnostics
                .translated
                .record("content: var() in a generated box is not implemented");
        }

        let content = declarations.iter().rev().find_map(|declared| {
            let Property::Content(value) = &declared.property else {
                return None;
            };
            Some(value)
        })?;
        let ContentValue::Parts(parts) = content else {
            return None;
        };

        let hidden = declarations
            .iter()
            .rev()
            .find(|declared| {

                matches!(
                    &declared.property,
                    Property::DisplayNone | Property::DisplayGrid | Property::Display(_) | Property::DisplayListItem
                ) || matches!(&declared.property, Property::Deferred(held) if held.name == "display")
            })
            .is_some_and(|declared| matches!(declared.property, Property::DisplayNone));
        if hidden {
            return None;
        }
        if NO_CONTENT_BOX.contains(&tag) {
            self.diagnostics.translated.record(&format!(
                "content: not generated on {tag}, which holds no text"
            ));
            return None;
        }
        if matches!(
            origin_style.display,
            crate::contracts::Display::Table
                | crate::contracts::Display::RowGroup
                | crate::contracts::Display::Row
                | crate::contracts::Display::ColumnGroup
                | crate::contracts::Display::Column
        ) {
            self.diagnostics
                .translated
                .record("content: not generated on a table structure element");
            return None;
        }
        let saved = self.count_for_pseudo(&declarations);
        let size = self.size_of(origin, parts);
        if size > MAX_TEXT_BYTES || self.generated_bytes.saturating_add(size) > MAX_DOCUMENT_BYTES {
            self.leave_out_for_size(saved);
            return None;
        }
        let text = self.text_of(origin, parts, &origin_style.quotes);
        if text.is_empty() {
            if requests_box(&declarations) {
                self.diagnostics
                    .translated
                    .record("content: an empty generated box is not drawn");
            }
            return None;
        }
        let whitespace_only = text.trim().is_empty();
        let span = Node::generated_span(origin, text);
        self.pending = Some((std::rc::Rc::clone(origin), which));
        self.in_generated = true;
        let styled = self.style_node(&span, origin_style, link.cloned());
        self.in_generated = false;
        let mut styled = styled?;

        if whitespace_only
            && !matches!(
                styled.style.white_space,
                crate::contracts::WhiteSpace::Pre | crate::contracts::WhiteSpace::PreWrap
            )
        {
            return None;
        }
        self.admit_display(&mut styled.style);
        self.generated_bytes = self.generated_bytes.saturating_add(size);
        Some(styled)
    }

    fn leave_out_for_size(&mut self, saved: Option<Vec<super::counters::Instance>>) {
        self.counters.restore(saved);
        self.diagnostics
            .translated
            .record("content: generated text left out, over the size limit");
    }

    fn size_of(&self, origin: &Node, parts: &[ContentPart]) -> usize {
        self.counters.size_of(parts).saturating_add(
            parts
                .iter()
                .map(|part| match part {
                    ContentPart::Text(text) => text.len(),
                    ContentPart::Attribute(name) => origin.attr_len(name),

                    ContentPart::Counter { .. }
                    | ContentPart::Counters { .. }
                    | ContentPart::Quote(_) => 0,
                })
                .fold(0, usize::saturating_add),
        )
    }

    fn text_of(&mut self, origin: &Node, parts: &[ContentPart], quotes: &Quotes) -> String {
        parts
            .iter()
            .map(|part| match part {
                ContentPart::Text(text) => text.to_string(),
                ContentPart::Attribute(name) => origin.attr(name).unwrap_or_default(),
                ContentPart::Counter { .. }
                | ContentPart::Counters { .. }
                | ContentPart::Quote(_) => self.counters.text_of(part, quotes).unwrap_or_default(),
            })
            .collect()
    }

    fn admit_display(&mut self, style: &mut ComputedStyle) {
        use crate::contracts::Display;
        if !matches!(
            style.display,
            Display::Inline | Display::Block | Display::InlineBlock
        ) {
            self.diagnostics
                .translated
                .record("display on generated content is drawn inline");
            style.display = Display::Inline;
        }
        if style.list.item {
            self.diagnostics.translated.record(
                "display: list-item on generated content is drawn inline, without a marker",
            );
            style.list.item = false;
            style.display = Display::Inline;
        }
    }
}

fn requests_box(declarations: &[&super::Declared]) -> bool {
    declarations.iter().any(|declared| {
        matches!(
            &declared.property,
            Property::Background(_)
                | Property::RadialImage { .. }
                | Property::BackgroundShorthand(_)
                | Property::BackgroundImage(Some(_))
                | Property::Border(_)
                | Property::Width(_)
                | Property::Height(_)
        )
    }) || defers(declarations, |name| {
        name.starts_with("background")
            || name.starts_with("border")
            || name == "width"
            || name == "height"
    })
}
