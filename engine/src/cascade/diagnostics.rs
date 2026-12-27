use super::{Sampled, Warning, css};

#[derive(Default)]
pub(super) struct Diagnostics {
    pub(super) unsupported: Sampled,
    pub(super) malformed: Sampled,

    pub(super) translated: Sampled,
    pub(super) media_unsupported: Sampled,
    pub(super) media_malformed: Sampled,
    pub(super) media_too_deep: usize,
    pub(super) unterminated: bool,
    pub(super) refused: Sampled,
    pub(super) page_selectors: Sampled,

    pub(super) out_of_range: Sampled,

    pub(super) html_attributes: Sampled,

    pub(super) presentation: Sampled,
}

pub(super) const UNIMPLEMENTED_ATTRIBUTES: &[&str] = &[
    "colspan",
    "rowspan",
    "cellpadding",
    "cellspacing",
    "bgcolor",
    "background",
    "align",
    "valign",
    "border",
    "nowrap",
    "width",
    "height",
    "color",
    "size",
    "face",
    "noshade",
    "frame",
    "rules",
    "bordercolor",
    "hspace",
    "vspace",
    "clear",
    "text",
    "link",
    "vlink",
    "alink",
    "topmargin",
    "bottommargin",
    "leftmargin",
    "rightmargin",
    "marginwidth",
    "marginheight",
];

pub(super) const UNDRAWN_ELEMENTS: &[(&str, &str)] = &[
    ("textarea", "a form control"),
    ("input", "a form control"),
    ("select", "a form control"),
    ("button", "a form control"),
    ("progress", "a progress indicator"),
    ("meter", "a gauge"),
    ("math", "mathematics"),
    ("canvas", "graphics"),
    ("video", "video"),
    ("iframe", "embedded content"),
    ("object", "embedded content"),
    ("embed", "embedded content"),
    ("fieldset", "a frame around a group"),
];

pub(super) fn undrawn_meaning(tag: &str, input_type: Option<&str>) -> Option<&'static str> {
    if tag == "input" && input_type.is_some_and(|kind| kind.eq_ignore_ascii_case("hidden")) {
        return None;
    }
    UNDRAWN_ELEMENTS
        .iter()
        .find(|(name, _)| *name == tag)
        .map(|(_, meaning)| *meaning)
}

impl Diagnostics {
    pub(super) fn absorb(&mut self, parsed: &css::Parsed) {
        let css::Parsed {
            declarations: _,
            names: _,
            unsupported,
            malformed,
            translated,
        } = parsed;
        self.unsupported.merge(unsupported);
        self.malformed.merge(malformed);
        self.translated.merge(translated);
    }

    pub(super) fn into_warnings(self) -> Vec<Warning> {
        let mut warnings = Vec::new();
        if !self.unsupported.is_empty() {
            warnings.push(Warning::CssNotImplemented {
                count: self.unsupported.total,
                examples: self.unsupported.samples,
            });
        }
        if !self.translated.is_empty() {
            warnings.push(Warning::CssTranslated {
                count: self.translated.total,
                examples: self.translated.samples,
            });
        }
        if !self.malformed.is_empty() {
            warnings.push(Warning::CssMalformed {
                count: self.malformed.total,
            });
        }
        if self.unterminated {
            warnings.push(Warning::CssUnterminatedBlock);
        }
        if !self.media_unsupported.is_empty() {
            warnings.push(Warning::MediaQueriesNotSupported {
                count: self.media_unsupported.total,
                examples: self.media_unsupported.samples,
            });
        }
        if !self.media_malformed.is_empty() {
            warnings.push(Warning::MediaQueriesMalformed {
                count: self.media_malformed.total,
                examples: self.media_malformed.samples,
            });
        }
        if self.media_too_deep > 0 {
            warnings.push(Warning::MediaNestingTooDeep {
                count: self.media_too_deep,
            });
        }
        if !self.refused.is_empty() {
            warnings.push(Warning::SelectorsNotSupported {
                count: self.refused.total,
                examples: self.refused.samples,
            });
        }
        if !self.page_selectors.is_empty() {
            warnings.push(Warning::CssPageSelectorNotSupported {
                count: self.page_selectors.total,
                examples: self.page_selectors.samples,
            });
        }
        if !self.presentation.is_empty() {
            warnings.push(Warning::ElementPresentationNotImplemented {
                count: self.presentation.total,
                examples: self.presentation.samples,
            });
        }
        if !self.out_of_range.is_empty() {
            warnings.push(Warning::CssValueOutOfRange {
                count: self.out_of_range.total,
                examples: self.out_of_range.samples,
            });
        }
        if !self.html_attributes.is_empty() {
            warnings.push(Warning::HtmlAttributesNotImplemented {
                count: self.html_attributes.total,
                examples: self.html_attributes.samples,
            });
        }
        warnings
    }
}
