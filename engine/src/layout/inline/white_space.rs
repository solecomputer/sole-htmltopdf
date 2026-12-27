use super::contracts::{BoxStyle, InlinePiece, Run};

pub(crate) fn push_text(style: &BoxStyle, text: String, out: &mut Vec<InlinePiece>) {
    if !style.white_space.keeps_newlines() {
        out.push(InlinePiece::Run(Run::of(style, text)));
        return;
    }
    for (position, line) in text.split('\n').enumerate() {
        if position > 0 {
            out.push(InlinePiece::Break);
        }
        if line.is_empty() {
            continue;
        }
        let line = if style.white_space.keeps_spaces() {
            expand_tabs(line, column(out), style.tab_size.columns())
        } else {
            line.to_owned()
        };
        out.push(InlinePiece::Run(Run::of(style, line)));
    }
}

fn column(pieces: &[InlinePiece]) -> usize {
    pieces
        .iter()
        .rev()
        .map_while(|piece| match piece {
            InlinePiece::Run(run) => Some(run.text.chars().count()),
            InlinePiece::Flex(_)
            | InlinePiece::InlineBlock(_)
            | InlinePiece::Break
            | InlinePiece::Image(..)
            | InlinePiece::Mark(_) => None,
        })
        .sum()
}

#[must_use]
fn expand_tabs(line: &str, start: usize, tab_size: usize) -> String {
    let mut column = start;
    let mut expanded = String::with_capacity(line.len());
    for character in line.chars() {
        if character == '\t' {
            let spaces = if tab_size == 0 {
                0
            } else {
                tab_size - column % tab_size
            };
            expanded.extend(std::iter::repeat_n(' ', spaces));
            column += spaces;
        } else {
            expanded.push(character);
            column += 1;
        }
    }
    expanded
}
