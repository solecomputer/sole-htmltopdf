mod edges;
mod parse;

pub(crate) use edges::{EdgeError, parse_edges, parse_margin_edges};
pub(crate) use parse::{
    Outcome, drive_declarations, finish_declaration, keyword, parse_declarations,
    parse_declarations_in, parse_font_size, parse_font_weight, parse_length_value,
    parse_line_height, parse_substituted, parse_width, value_of,
};
