use crate::contracts::{BreakInside, LineLimits, UsableHeight};

#[derive(Debug, Clone, Copy, PartialEq)]
struct Keep {
    first: usize,
    end: usize,
    top: f32,
    bottom: f32,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Keeps {
    asked: Vec<Keep>,
}

#[derive(Debug)]
pub(crate) struct Honoured(Vec<Keep>);

impl super::contracts::Sink<'_> {
    pub(crate) fn keep(&mut self, asked: BreakInside, first: usize, top: Option<f32>, bottom: f32) {
        match asked {
            BreakInside::Auto => return,
            BreakInside::Avoid => {}
        }
        let Some(owned) = self.units.as_slice().get(first..) else {
            return;
        };
        let (Some(head), Some(tail)) = (owned.first(), owned.last()) else {
            return;
        };

        let top = top.map_or(head.top().get(), |top| top.min(head.top().get()));
        let bottom = bottom.max(tail.top().get() + tail.height().get());
        let end = self.units.len();
        if let Some(breaks) = self.breaks.as_deref_mut() {
            breaks.keeps.asked.push(Keep {
                first,
                end,
                top,
                bottom,
            });
        }
    }
}

impl super::contracts::Sink<'_> {
    pub(crate) fn keep_lines(&mut self, first: usize, limits: LineLimits) {
        let end = self.units.len();
        let Some(breaks) = self.breaks.as_deref_mut() else {
            return;
        };
        for boundary in first.saturating_add(1)..end {
            let before = boundary - first;
            let after = end - boundary;
            if before < limits.orphans.get() || after < limits.widows.get() {
                breaks.avoided.insert(boundary);
            }
        }
    }
}

impl Keeps {
    pub(crate) fn honoured(
        &self,
        usable: UsableHeight,
        forced: &[super::contracts::ForcedBreak],
    ) -> (Honoured, usize) {
        let mut too_tall = 0_usize;
        let mut fitting: Vec<Keep> = Vec::new();
        for keep in &self.asked {
            let after = forced.partition_point(|point| point.unit <= keep.first);
            if forced.get(after).is_some_and(|point| point.unit < keep.end) {
                continue;
            }
            if UsableHeight::fits(keep.bottom - keep.top, usable.get()) {
                fitting.push(*keep);
            } else {
                too_tall = too_tall.saturating_add(1);
            }
        }

        fitting.sort_by(|a, b| a.first.cmp(&b.first).then(b.end.cmp(&a.end)));
        fitting.dedup_by(|next, held| next.first < held.end);
        (Honoured(fitting), too_tall)
    }
}

impl Honoured {
    pub(crate) fn retreat(&self, page_first: usize, cut: usize) -> Option<(usize, f32)> {
        let before = self.0.partition_point(|keep| keep.first <= cut);
        let keep = self.0.get(before.checked_sub(1)?)?;
        (cut < keep.end && keep.first > page_first).then_some((keep.first, keep.top))
    }

    pub(crate) fn cut(
        &self,
        breaks: &super::contracts::Breaks,
        page_first: usize,
        fitted: usize,
        forced_at: Option<usize>,
    ) -> (usize, Option<(usize, f32)>) {
        let moved = self.retreat(page_first, fitted);
        let usual = (moved.map_or(fitted, |(first, _)| first), moved);
        if forced_at.is_some_and(|forced| forced <= fitted) {
            return usual;
        }
        let (mut cut, mut moved) = usual;
        while breaks.avoided.contains(&cut) {
            let earlier = cut.saturating_sub(1);
            moved = self.retreat(page_first, earlier);
            cut = moved.map_or(earlier, |(first, _)| first);
            if cut <= page_first {
                return usual;
            }
        }
        (cut, moved)
    }
}
