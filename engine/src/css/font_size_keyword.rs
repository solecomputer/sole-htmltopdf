use crate::contracts::Spacing;

const STEP: f32 = 1.2;

#[must_use]
pub(super) fn spacing_of(word: &str) -> Option<Spacing> {
    let pixels = |pixels: f32| Spacing::points(pixels * 72.0 / 96.0);
    Some(match word.to_ascii_lowercase().as_str() {
        "xx-small" => pixels(9.0),
        "x-small" => pixels(10.0),
        "small" => pixels(13.0),
        "medium" => pixels(16.0),
        "large" => pixels(18.0),
        "x-large" => pixels(24.0),
        "xx-large" => pixels(32.0),
        "xxx-large" => pixels(48.0),
        "larger" => Spacing::em(STEP),
        "smaller" => Spacing::em(1.0 / STEP),
        _ => return None,
    })
}
