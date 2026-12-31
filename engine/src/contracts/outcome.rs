#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfBytes(Vec<u8>);

impl PdfBytes {
    #[must_use]
    pub const fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    #[must_use]
    pub fn into_vec(self) -> Vec<u8> {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum Warning {
    #[error("in input #{occurrence}: {inner}")]
    Document {
        occurrence: std::num::NonZeroUsize,
        inner: Box<Warning>,
    },

    #[error(
        "the explicit device DPI request was ignored: this legacy profile does not evaluate resolution queries; use modern mode for intended-device styling"
    )]
    DeviceResolutionIgnoredInLegacy,

    #[error(
        "{count} authored font source(s) were refused (for example: {}); the document kept its visible fallback",
        examples.join(", ")
    )]
    AuthoredFontsRefused { count: usize, examples: Vec<String> },

    #[error(
        "{count} authored font face(s) were ignored because embedded authored fonts are modern-only"
    )]
    AuthoredFontsIgnoredInLegacy { count: usize },

    #[error(
        "{count} furniture-local @font-face rule(s) were ignored; furniture may reuse a face acquired by the body but cannot acquire one"
    )]
    FurnitureFontFacesIgnored { count: usize },

    #[error("authored font acquisition reached its {kind} ceiling of {maximum}")]
    AuthoredFontResourceLimit { kind: &'static str, maximum: usize },

    #[error(
        "{count} authored-font text run(s) were kept in visible fallback because {reason}; first: {first:?}"
    )]
    AuthoredTextRefused {
        count: usize,
        reason: &'static str,
        first: String,
    },

    #[error(
        "{count} text run(s) were set in the default font because no font they ask for is available in the weight, style and characters needed; first asked for: {first:?}"
    )]
    FontFamiliesUnavailable { count: usize, first: String },

    #[error(
        "{count} oversized authored-font token(s) were shaped in grapheme-safe chunks; cross-chunk shaping context was unavailable; first: {first:?}"
    )]
    AuthoredShapingContextSplit { count: usize, first: String },

    #[error(
        "{count} used authored font face(s) could not be embedded within the subset-output contract; their text kept visible fallback"
    )]
    AuthoredFontsNotEmbedded { count: usize },

    #[error(
        "{count} box(es) may be painted past the {edge} edge of the paper every \
         page class shares, the furthest by {worst}pt: {remedy}"
    )]
    BoxOutsideTheSheet {
        count: usize,
        worst: f32,
        edge: SheetEdge,
        remedy: &'static str,
    },

    #[error(
        "{count} line(s) may reach past the edge of the paper every page class \
         shares, the furthest by {worst}pt: this is the text's ADVANCE, so some of it may be side \
         bearing rather than ink — reduce the font size, allow a break, or \
         widen the page"
    )]
    TextReachesPastTheSheet { count: usize, worst: f32 },

    #[error(
        "{count} image(s) were scaled down to fit, the smallest to {smallest:.2} \
         of the size asked for: they are indivisible, so fitting them keeps \
         the whole picture where overflowing would lose part of it"
    )]
    ImageScaledToFit { count: usize, smallest: f32 },

    #[error(
        "the {band} band's HTML needs {needed}pt of {axis} but its margin box \
         has only {available}pt, on {count} page(s) starting at page \
         {first_page}: {remedy}"
    )]
    FurnitureTooBig {
        band: &'static str,

        count: usize,
        first_page: usize,

        remedy: &'static str,

        axis: super::Axis,
        needed: f32,
        available: f32,
    },

    #[error(
        "the {band} band's HTML has {kind} ({count}), which this version \
         does not draw in a margin: the text was drawn and the rest was not"
    )]
    FurnitureInkNotDrawn {
        band: &'static str,
        kind: &'static str,
        count: usize,
    },

    #[error(
        "{count} image(s) in the band are not drawn: this version draws text \
         in a margin band and nothing else. The alt text was rendered instead"
    )]
    FurnitureImageNotDrawn { count: usize },

    #[error(
        "the {box_name} box of the {band} band was declared in the document \
         and is drawn by the band's HTML instead: a subdocument occupies one \
         box, and the other two are unaffected"
    )]
    FurnitureBoxDisplaced {
        band: &'static str,
        box_name: &'static str,
    },

    #[error("the {band} band's HTML could not be compiled and was not drawn: {reason}")]
    FurnitureDocumentRefused { band: &'static str, reason: String },

    #[error("the {band} band's HTML uses {notice:?}")]
    FurnitureTemplate {
        band: &'static str,
        notice: super::TemplateNotice,
    },

    #[error("in the {band} band's HTML: {inner}")]
    FurnitureDocument {
        band: &'static str,
        inner: Box<Warning>,
    },

    #[error(
        "{count} inline element(s) declare a border. Borders on inline boxes \
         are not implemented and were not drawn"
    )]
    BorderOnInlineBox { count: usize },

    #[error(
        "Block layout inside inline content was flattened. Box spacing, sizing, backgrounds, \
         borders, outlines, shadows and list markers may be lost. Text may lose contrast. \
         Use a block wrapper to keep the layout"
    )]
    FlattenedBlock,

    #[error(
        "{count} bordered box(es) have content on one page but a border box \
         that leaves it; their borders were not drawn. Shrinking a border box \
         to its page is not implemented"
    )]
    BorderLeavesItsPage { count: usize },

    #[error(
        "{count} outline(s) were not drawn: the ring is too small, the box \
         holds no content to place it on, content pulled out of it by a negative \
         margin or a table cell split across pages leaves it, or it sits in a multi-column container"
    )]
    OutlineNotDrawn { count: usize },

    #[error(
        "{count} box shadow(s) were not drawn: the box holds no content to cast it from, \
         it sits in a multi-column container or leaves its container, or the document \
         holds more shadow layers than are drawn"
    )]
    BoxShadowNotDrawn { count: usize },

    #[error(
        "{count} box(es) asked for rounded corners and are drawn square: \
         rounding applies to a block box that sits whole on one page, in \
         ordinary flow, with no border or one border all round, and enough \
         padding to clear its corners"
    )]
    BorderRadiusNotDrawn { count: usize },

    #[error(
        "{count} border(s) or background(s) enclose content that does not sit \
         inside them — usually a negative margin pulling content out of its \
         own box — and were not drawn"
    )]
    BorderDoesNotEncloseItsContent { count: usize },

    #[error(
        "{count} table row(s) or row group(s) declare a border. Row and \
         row-group boxes are not generated, so their borders were not drawn"
    )]
    BorderOnRowOrRowGroup { count: usize },

    #[error(
        "{count} table cell(s) span past the grid-column bound of their row; their \
         colspan was shortened to stop at it"
    )]
    ColspanClamped { count: usize },

    #[error(
        "{count} multi-column container(s) are too narrow for their declared \
         columns and were laid out as one column"
    )]
    ColumnsTooNarrow { count: usize },

    #[error(
        "{count} border(s) or background(s) on boxes inside multi-column containers \
         were not drawn; columns do not paint child borders or backgrounds yet"
    )]
    ColumnBordersNotDrawn { count: usize },

    #[error(
        "{count} multi-column container(s) filled fewer columns than declared: \
         a child box is not split across columns"
    )]
    ColumnsUnfilled { count: usize },

    #[error(
        "{count} multi-column container(s) inside a table cell, flex item, inline box or \
         column were laid out as ordinary blocks: multi-column is page-level only so far"
    )]
    ColumnsNested { count: usize },

    #[error(
        "{count} multi-column container(s) nested in a table cell, flex item or column: \
         column-gap: percentage was not applied, because multi-column is page-level only so far"
    )]
    ColumnGapsNested { count: usize },

    #[error(
        "{count} multi-column container(s) whose column-width fits more columns than the \
         100 this version lays out: laid out as 100"
    )]
    ColumnWidthClamped { count: usize },

    #[error(
        "{count} multi-column container(s) with too many child boxes were \
         balanced top-down, not to the least column height"
    )]
    ColumnsUnbalanced { count: usize },

    #[error(
        "{count} table cell(s) with vertical-align: baseline are aligned at the top: their first item is a nested table or flex row, or their row is taller than a page"
    )]
    CellBaselineUnmeasured { count: usize },

    #[error(
        "{count} page break(s) asked for or against inside a table, on a flex item or on inline content were not applied; put it on a block around them"
    )]
    PageBreakNotApplied { count: usize },

    #[error(
        "{count} block(s) asked to stay on one page are taller than a page, so they were split"
    )]
    KeptBlockSplit { count: usize },

    #[error(
        "{count} page break(s) asked for a left, right, recto or verso page that this version does not choose; the break was made without that side"
    )]
    PageSideNotChosen { count: usize },

    #[error(
        "{count} page break(s) asked for a left, right, recto or verso page that a later break in the flow overruled; the later side was used"
    )]
    SideBreakSuperseded { count: usize },

    #[error(
        "{count} image(s) share a line with other content and were not drawn; \
         their alt text was rendered instead. This version draws an image that \
         is the only content on its line"
    )]
    ImageSharesItsLine { count: usize },

    #[error(
        "{edge} asks for {needed}pt of a margin that leaves {available}pt; that band was not drawn"
    )]
    FurnitureRefused {
        edge: &'static str,
        needed: f32,
        available: f32,
    },

    #[error(
        "page furniture slots overlap on {count} page(s); all of them are \
         drawn where they were placed"
    )]
    FurnitureSlotsOverlap { count: usize },

    #[error("{name} was asked for and no such fact was supplied; it is empty")]
    FurnitureFactMissing { name: &'static str },

    #[error("{count} image(s) were not drawn: {cause}")]
    ImageSkipped { count: usize, cause: &'static str },

    #[error(
        "{count} list marker picture(s) were not drawn; the marker type stood in where it has one: {cause}"
    )]
    MarkerImageNotDrawn { count: usize, cause: &'static str },

    #[error(
        "{count} image(s) carry a colour profile this version ignores; their colours may shift"
    )]
    ImageColourProfileIgnored { count: usize },

    #[error(
        "{count} image(s) carry an EXIF orientation this version cannot read; they are drawn as stored"
    )]
    ImageOrientationUnread { count: usize },

    #[error(
        "{count} CMYK JPEG image(s) were converted to RGB by a fixed formula; their colours can differ from a print proof, and one with no Adobe marker may appear inverted"
    )]
    ImageCmykConverted { count: usize },

    #[error("{count} animated image(s) are drawn still, as their first frame")]
    ImageAnimationStilled { count: usize },

    #[error(
        "{count} RGB image(s) were left in colour by partial grayscale; use grayscale image sources or --no-images"
    )]
    GrayscaleImagesUnchanged { count: usize },

    #[error(
        "{count} line(s) taller than the page had empty leading trimmed to \
         fit ({points}pt in total). No content was lost: the text they carry \
         is drawn, and only space with nothing in it was removed"
    )]
    LeadingTrimmedToFit { count: usize, points: f32 },

    #[error(
        "{count} bordered block(s) named no page and their borders were not \
         drawn. This is not a limitation: please report the document"
    )]
    BorderOnFragmentedBlock { count: usize },

    #[error(
        "{count} HTML attribute(s) that affect layout are not implemented \
         (for example: {}). They were ignored.",
        examples.join(", ")
    )]
    HtmlAttributesNotImplemented { count: usize, examples: Vec<String> },

    #[error(
        "list-item markers (bullets and numbering) are not implemented for {count} element(s); display:list-item is treated as display:block"
    )]
    ListMarkersNotImplemented { count: usize },

    #[error(
        "{count} character(s) have no font in this PDF (first was {first:?}); \
         they are written as themselves for the reader's fonts to show, and \
         some readers may not show them or preserve bold and italic; supply a font with @font-face to fix \
         how they look"
    )]
    UnrepresentableCharacters { count: usize, first: char },

    #[error("could not read {path}: {cause} — continued without it")]
    ResourceSkipped { path: String, cause: String },

    #[error(
        "links were not created (fragment: {fragment}, relative: {relative}, \
         scheme-relative: {scheme_relative}, disallowed scheme: \
         {disallowed_scheme}, malformed: {malformed}, oversized: {oversized}, \
         unavailable in profile: {profile_unavailable}, unavailable in \
         furniture: {furniture_unavailable})"
    )]
    LinksNotCreated {
        fragment: usize,
        relative: usize,
        scheme_relative: usize,
        disallowed_scheme: usize,
        malformed: usize,
        oversized: usize,

        profile_unavailable: usize,
        furniture_unavailable: usize,
    },

    #[error(
        "{count} hyperlink annotation(s) were omitted after the document's \
         {limit}-annotation safety limit was reached"
    )]
    LinkAnnotationsOmitted { count: usize, limit: usize },

    #[error(
        "{count} outline item(s) were omitted after the document's \
         {limit}-item safety limit was reached"
    )]
    BookmarksOmitted { count: usize, limit: usize },

    #[error(
        "recovered from {count} markup error(s); the first was: {first}. \
         The document was rendered as a browser would interpret it."
    )]
    MarkupRecovered { count: usize, first: String },

    #[error(
        "{count} CSS declaration(s) use properties this version does not \
         implement (for example: {}). They were ignored.",
        examples.join(", ")
    )]
    CssNotImplemented { count: usize, examples: Vec<String> },

    #[error(
        "{count} CSS declaration(s) ask for something this version draws \
         differently (for example: {}). Wherever they apply, the page differs \
         from what was written.",
        examples.join(", ")
    )]
    CssTranslated { count: usize, examples: Vec<String> },

    #[error(
        "{count} element(s) are not drawn the way the markup means them (for \
         example: {}). The page differs from what the markup says.",
        examples.join(", ")
    )]
    ElementPresentationNotImplemented { count: usize, examples: Vec<String> },

    #[error("{count} malformed CSS declaration(s) could not be parsed and were skipped")]
    CssMalformed { count: usize },

    #[error(
        "a malformed CSS block was never closed; it and everything after it in that \
         stylesheet were skipped"
    )]
    CssUnterminatedBlock,

    #[error(
        "{count} media quer(y/ies) use conditions this version cannot \
         evaluate (for example: {}); their rules were not applied.",
        examples.join(", ")
    )]
    MediaQueriesNotSupported { count: usize, examples: Vec<String> },

    #[error(
        "{count} media quer(y/ies) could not be parsed (for example: {}); \
         their rules were not applied.",
        examples.join(", ")
    )]
    MediaQueriesMalformed { count: usize, examples: Vec<String> },

    #[error(
        "{count} conditional group(s) nest deeper than this version parses; \
         they were skipped whole"
    )]
    MediaNestingTooDeep { count: usize },

    #[error(
        "{count} CSS declaration(s) parsed but resolved to a value this \
         version cannot represent (for example: {}). They were ignored, and \
         the value that would otherwise apply was kept.",
        examples.join(", ")
    )]
    CssValueOutOfRange { count: usize, examples: Vec<String> },

    #[error(
        "could not load stylesheet {path}: {cause} — the document was \
         rendered without it"
    )]
    StylesheetSkipped { path: String, cause: String },

    #[error("stylesheet {path}: {}", issues.join("; "))]
    StylesheetDiagnostics { path: String, issues: Vec<String> },

    #[error(
        "stylesheet {href} was not loaded: this document has no base to \
         resolve relative references against (it did not come from a file)"
    )]
    StylesheetUnresolvable { href: String },

    #[error(
        "{count} selector(s) use syntax this version does not support (for \
         example: {}) and their rules were not applied.",
        examples.join(", ")
    )]
    SelectorsNotSupported { count: usize, examples: Vec<String> },

    #[error(
        "{count} page selector(s) are outside this version's unqualified @page support (for example: {}); their page rules were not applied.",
        examples.join(", ")
    )]
    CssPageSelectorNotSupported { count: usize, examples: Vec<String> },

    #[error("authored @page size or margins were ignored: {reason}")]
    AuthorPageIgnored { reason: &'static str },

    #[error(
        "{count} page-context margin(s) were not applied (for example: {}); the page's own margin was used.",
        examples.join(", ")
    )]
    PageContextMarginNotApplied { count: usize, examples: Vec<String> },

    #[error(
        "the text area of {class} is the shortest, so every page is fitted to it: {rows_split} row(s) split, {units_scaled} picture(s) scaled down and {keeps_split} kept block(s) split to fit it"
    )]
    ShortestPageLimited {
        rows_split: usize,
        units_scaled: usize,
        keeps_split: usize,
        class: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RenderOutcome {
    pub pdf: PdfBytes,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SheetEdge {
    Left,

    Right,
}

impl std::fmt::Display for SheetEdge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Left => "left",
            Self::Right => "right",
        })
    }
}
