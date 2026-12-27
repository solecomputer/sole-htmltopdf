use crate::contracts::{ClassFrames, Error, Page};

pub(super) fn draw_spanning(
    decoration: &crate::layout::Decoration,
    pieces: &crate::contracts::PieceMap,
    pages: &mut [Page],
    page_anchor: &[f32],
    frames: ClassFrames,
) -> Result<bool, Error> {
    let mut reached: Vec<usize> = Vec::new();
    for member in decoration.members() {
        for piece in pieces.pieces(*member) {
            if !reached.contains(&piece.page()) {
                reached.push(piece.page());
            }
        }
    }
    let (Some(first), Some(last)) = (reached.iter().min().copied(), reached.iter().max().copied())
    else {
        return Ok(false);
    };
    for page in first..=last {
        if let (Some(target), Some(anchor)) = (pages.get_mut(page), page_anchor.get(page).copied())
        {
            let frame = frames.of_index(page);
            super::push_fragment_sides(
                &mut target.decorations,
                decoration,
                anchor,
                frame.margin().top.get(),
                frame.usable_height().get(),
            )?;
        }
    }
    Ok(true)
}
