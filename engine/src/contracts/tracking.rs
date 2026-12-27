use crate::font::PositionedRun;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Tracking {
    letter: f32,
    word: f32,
}

const FLOOR_EM: f32 = -0.1;

const CEILING_EM: f32 = 10.0;

impl Tracking {
    #[must_use]
    pub(crate) fn limit(points: f32, size: crate::contracts::FontSize) -> (f32, bool) {
        let limited = points.clamp(FLOOR_EM * size.get(), CEILING_EM * size.get());
        (limited, limited.to_bits() != points.to_bits())
    }

    pub(crate) const NONE: Self = Self {
        letter: 0.0,
        word: 0.0,
    };

    #[must_use]
    pub(crate) fn try_new(letter: f32, word: f32) -> Option<Self> {
        (letter.is_finite() && word.is_finite()).then_some(Self { letter, word })
    }

    #[must_use]
    pub(crate) const fn letter(self) -> f32 {
        self.letter
    }

    #[must_use]
    pub(crate) const fn word(self) -> f32 {
        self.word
    }

    #[must_use]
    pub(crate) fn is_none(self) -> bool {
        self.letter == 0.0 && self.word == 0.0
    }

    #[must_use]
    pub(crate) fn extra(self, text: &str) -> f32 {
        if self.is_none() {
            return 0.0;
        }
        let (mut characters, mut spaces) = (0_usize, 0_usize);
        for character in text.chars() {
            characters = characters.saturating_add(1);
            if character == ' ' {
                spaces = spaces.saturating_add(1);
            }
        }
        Self::times(characters, self.letter) + Self::times(spaces, self.word)
    }

    fn times(count: usize, each: f32) -> f32 {
        let mut total = 0.0_f32;
        let mut left = count;
        while left > 0 {
            let chunk = u16::try_from(left).unwrap_or(u16::MAX);
            total += f32::from(chunk) * each;
            left -= usize::from(chunk);
        }
        total
    }

    #[must_use]
    pub(crate) fn applied_to(self, mut run: PositionedRun) -> PositionedRun {
        if self.is_none() {
            return run;
        }
        let mut total = 0.0_f32;
        let mut last_group = 0.0_f32;
        let count = run.glyphs.len();
        for index in 0..count {
            let cluster = run.glyphs.get(index).map(|glyph| glyph.cluster);
            let next = run.glyphs.get(index + 1).map(|glyph| glyph.cluster);
            if cluster.is_none() || cluster == next {
                continue;
            }
            let is_space = cluster
                .and_then(|at| run.source.get(usize::try_from(at).unwrap_or(usize::MAX)..))
                .is_some_and(|rest| rest.starts_with(' '));
            let addition = self.letter + if is_space { self.word } else { 0.0 };
            if let Some(glyph) = run.glyphs.get_mut(index) {
                glyph.x_advance += addition;
            }
            total += addition;
            last_group = addition;
        }
        run.advance += total;
        run.selection_right += total - last_group;
        run
    }
}
