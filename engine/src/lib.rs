#![forbid(unsafe_code)]

mod acquire;
mod allowances;
mod bands;
mod bookmarks;
mod boxes;
mod cascade;
mod compose;
mod contracts;
mod css;
mod display;
mod dom;
mod emulation;
mod encoding;
mod font;
mod fragments;
mod image;
mod inputs;
mod intent;
mod job;
mod layout;
mod line_break;
mod list_markers;
mod metrics;
mod outlines;
mod paginate;
mod parse;
mod pdf;
mod reader_text;
mod rendering;
mod requests;
mod selector;
mod space;
mod svg;

pub use contracts::{
    Axis, BUILT_IN, BandSource, BookmarkChoice, BookmarkDepth, BoxContent, BoxNode, BoxTree,
    Bundle, Colours, ColumnGap, ComputedStyle, DEFAULT_MAX_DEPTH, DEFAULT_MAX_INPUT_BYTES,
    DEFAULT_MAX_NODES, DEFAULT_PAGE_MARGIN_POINTS, DeviceDpi, DisplayItem, DisplayList,
    DisplayPage, Doctype, DocumentBase, DocumentContext, DocumentFacts, Dom, Edges, Error,
    ExternalLinks, FlowFragment, FontSize, FragmentTree, Furniture, GapValue, HostError,
    HtmlQuirksMode, ImageRequest, Images, InputRef, InternalLinks, Length, MarginBand, MarginRule,
    Medium, Opacity, OutputColours, Page, PageOrientation, PageSize, PageToken, Pages, PdfBytes,
    Piece, PlacedFragment, PositionedRun, RenderHost, RenderMode, RenderOptions, RenderOutcome,
    Requester, Rgb, RoundedOutline, Slot, SmartShrinking, StyledTree, StylesheetRef, SubdocumentId,
    TemplateNotice, VerticalPlacement, Warning, Zoom, builtin_token, parse_template, resolve_token,
};

pub use encoding::Encoding;
pub use metrics::Face;
pub use rendering::{render, render_documents};
