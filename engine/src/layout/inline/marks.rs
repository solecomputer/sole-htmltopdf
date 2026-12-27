use super::contracts::{Piece, Run, Token};

#[must_use]
pub(crate) fn make_room(
    line: &[&Token],
    runs: &[Run],
    line_height: f32,
    baseline_offset: f32,
) -> (f32, f32) {
    let members = || line.iter().filter_map(|token| runs.get(token.run));
    let (above, below) = members()
        .filter(|run| run.marks.raise != 0.0 && run.picture.is_none())
        .fold((0.0_f32, 0.0_f32), |(above, below), run| {
            let (ink_above, ink_below) = run.ink_extent();
            (
                above.max(ink_above - baseline_offset),
                below.max(ink_below - (line_height - baseline_offset)),
            )
        });
    super::pictures::make_room(
        members(),
        line_height + above + below,
        baseline_offset + above,
    )
}

#[must_use]
pub(crate) fn rules_of(piece: &Piece, runs: &[Run]) -> Option<crate::contracts::TextRules> {
    let closing = piece
        .closing_space
        .and_then(|(owner, advance)| runs.get(owner).map(|owner| (&owner.marks, advance)));
    runs.get(piece.run)?.marks.rules(piece.width, closing)
}
