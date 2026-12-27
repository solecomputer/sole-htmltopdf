mod aspect_ratio;
mod border;
mod box_shadow;
mod breaks;
mod calc;
mod colour_function;
mod column_rule;
mod content;
mod contracts;
mod counters;
mod custom;
mod declarations;
mod decoration;
mod empty_cells;
mod flex;
mod font_face;
mod font_family;
mod font_shorthand;
mod font_size_keyword;
mod inert;
mod lists;
mod logical_size;
mod math;
mod max_height;
mod max_width;
mod media;
mod min_height;
mod min_width;
mod object_position;
mod opacity;
mod page;
mod quotes;
mod radius;
mod resolution;
mod scan;
mod sides;
mod small_caps;
mod spacing_text;
mod stylesheet;
mod supports;
mod tab_size;
mod table;
mod text_align_last;
mod text_indent;
mod text_shadow;
mod text_transform;
mod underline_offset;
mod visibility;
mod white_space;
mod word_wrap;

pub(crate) use border::{
    Components as BorderComponents, Side as BorderSideName, SpecifiedColour,
    Update as BorderUpdate, paint_colour,
};
pub(crate) use column_rule::{MEDIUM_WIDTH as RULE_MEDIUM_WIDTH, RuleDeclaration};
pub(crate) use contracts::{
    BackgroundValue, ContentPart, ContentValue, Declared, DeclaredGap, DeclaredLineHeight,
    DeclaredTrackMinimum, DecorationThickness, FlexContainerUpdate, FlexItemUpdate,
    MAX_LENGTH_POINTS, MODERN_DEFAULT_STYLESHEET, NORMAL_LINE_HEIGHT, Origin, Parsed, Property,
    Rule, Sampled, Sheet, StylesheetContext, USER_AGENT_STYLESHEET,
};
pub(crate) use custom::{
    MAX_NESTING as MAX_VAR_NESTING, MAX_TEXT_BYTES as MAX_VAR_TEXT_BYTES,
    scan_text as scan_var_text,
};
pub(crate) use declarations::{Outcome, parse_declarations, parse_substituted};
pub(crate) use font_face::{FaceRule, FaceSource};
pub(crate) use media::{
    Admits as MediaAdmits, admits as media_admits, admits_quietly as media_admits_quietly,
};
pub(crate) use page::merge_furniture;
pub(crate) use stylesheet::parse_sheet;
