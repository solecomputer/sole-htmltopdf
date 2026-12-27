use super::Declared;
use super::css::{ContentPart, Property};
use super::walk::Walk;
use crate::contracts::{CounterName, CounterOps, ListStyleType, QuoteKind, Quotes};
use crate::list_markers;

const MAX_LIVE: usize = 4096;

#[derive(Debug, Clone)]
pub(super) struct Instance {
    name: CounterName,
    value: i32,

    run: usize,
}

#[derive(Debug, Default)]
pub(super) struct Counters {
    live: Vec<Instance>,
    run: usize,

    opened: usize,

    quote_depth: usize,
}

impl Counters {
    pub(super) fn enter(&mut self) -> (usize, usize) {
        let outer = self.run;
        self.opened += 1;
        self.run = self.opened;
        (self.live.len(), outer)
    }

    pub(super) fn leave(&mut self, mark: (usize, usize)) {
        self.live.truncate(mark.0);
        self.run = mark.1;
    }

    pub(super) fn save(&self) -> Vec<Instance> {
        self.live.clone()
    }

    pub(super) fn restore(&mut self, saved: Option<Vec<Instance>>) {
        if let Some(saved) = saved {
            self.live = saved;
        }
    }

    fn innermost(&mut self, name: &CounterName) -> Option<&mut Instance> {
        self.live.iter_mut().rev().find(|held| held.name == *name)
    }

    fn has_room(&self) -> bool {
        self.live.len() < MAX_LIVE
    }

    fn reset(&mut self, name: &CounterName, value: i32) -> bool {
        let run = self.run;
        if let Some(held) = self.innermost(name).filter(|held| held.run == run) {
            held.value = value;
            return true;
        }
        if !self.has_room() {
            return false;
        }
        self.live.push(Instance {
            name: name.clone(),
            value,
            run,
        });
        true
    }

    fn add(&mut self, name: &CounterName, by: i32) -> Option<()> {
        let held = self.instance(name)?;
        held.value = held.value.saturating_add(by);
        Some(())
    }

    fn instance(&mut self, name: &CounterName) -> Option<&mut Instance> {
        if self.innermost(name).is_none() && !self.reset(name, 0) {
            return None;
        }
        self.innermost(name)
    }

    fn set(&mut self, name: &CounterName, value: i32) -> Option<()> {
        self.instance(name)?.value = value;
        Some(())
    }

    fn value_of(&mut self, name: &CounterName) -> i32 {
        self.instance(name).map_or(0, |held| held.value)
    }

    fn values_of(&mut self, name: &CounterName) -> Vec<i32> {
        self.instance(name);
        let all: Vec<i32> = self
            .live
            .iter()
            .filter(|held| held.name == *name)
            .map(|held| held.value)
            .collect();
        if all.is_empty() { vec![0] } else { all }
    }

    pub(super) fn size_of(&self, parts: &[ContentPart]) -> usize {
        parts
            .iter()
            .map(|part| match part {
                ContentPart::Counter { .. } => NUMERAL_BYTES,
                ContentPart::Quote(_) => crate::contracts::MAX_MARK_BYTES,
                ContentPart::Counters {
                    name, separator, ..
                } => self
                    .live
                    .iter()
                    .filter(|held| held.name == *name)
                    .count()
                    .max(1)
                    .saturating_mul(NUMERAL_BYTES.saturating_add(separator.len())),
                ContentPart::Text(_) | ContentPart::Attribute(_) => 0,
            })
            .fold(0, usize::saturating_add)
    }

    fn quote(&mut self, kind: QuoteKind, quotes: &Quotes) -> String {
        let mark = |depth: usize, open: bool| {
            quotes
                .pair_at(depth)
                .map(|(opening, closing)| if open { opening } else { closing })
                .unwrap_or_default()
                .to_owned()
        };
        match kind {
            QuoteKind::Open => {
                let written = mark(self.quote_depth, true);
                self.quote_depth = self.quote_depth.saturating_add(1);
                written
            }

            QuoteKind::Close if self.quote_depth == 0 => String::new(),
            QuoteKind::Close => {
                self.quote_depth = self.quote_depth.saturating_sub(1);
                mark(self.quote_depth, false)
            }
            QuoteKind::NoOpen => {
                self.quote_depth = self.quote_depth.saturating_add(1);
                String::new()
            }
            QuoteKind::NoClose => {
                self.quote_depth = self.quote_depth.saturating_sub(1);
                String::new()
            }
        }
    }

    pub(super) fn text_of(&mut self, part: &ContentPart, quotes: &Quotes) -> Option<String> {
        match part {
            ContentPart::Quote(kind) => Some(self.quote(*kind, quotes)),
            ContentPart::Counter { name, style } => Some(numeral(*style, self.value_of(name))),
            ContentPart::Counters {
                name,
                separator,
                style,
            } => Some(
                self.values_of(name)
                    .into_iter()
                    .map(|value| numeral(*style, value))
                    .collect::<Vec<_>>()
                    .join(separator),
            ),
            ContentPart::Text(_) | ContentPart::Attribute(_) => None,
        }
    }
}

const NUMERAL_BYTES: usize = 16;

fn numeral(style: ListStyleType, value: i32) -> String {
    list_markers::numeral(style, value)
}

#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "Property is a long closed list; only the three counter kinds matter here"
)]
pub(super) fn ops_of(declarations: &[&Declared]) -> CounterOps {
    let mut ops = CounterOps::default();
    for declared in declarations {
        match &declared.property {
            Property::CounterReset(list) => ops.reset.clone_from(list),
            Property::CounterIncrement(list) => ops.increment.clone_from(list),
            Property::CounterSet(list) => ops.set.clone_from(list),
            _ => {}
        }
    }
    ops
}

impl Walk<'_> {
    pub(super) fn count_for_pseudo(&mut self, declarations: &[&Declared]) -> Option<Vec<Instance>> {
        if super::generated::defers(declarations, |name| name.starts_with("counter-")) {
            self.diagnostics
                .translated
                .record("counter-*: var() in a generated box is not implemented");
        }
        let ops = ops_of(declarations);
        let saved = (!ops.is_empty()).then(|| self.counters.save());
        self.apply_counters(&ops);
        saved
    }

    pub(super) fn apply_counters(&mut self, ops: &CounterOps) {
        for (name, value) in &ops.reset {
            if !self.counters.reset(name, *value) {
                self.diagnostics
                    .translated
                    .record("counter-reset: over 4096 live counters, the rest are not made");
            }
        }
        for (name, by) in &ops.increment {
            if self.counters.add(name, *by).is_none() {
                self.diagnostics
                    .translated
                    .record("counter-increment: not applied, past the live-counter limit");
            }
        }
        for (name, value) in &ops.set {
            if self.counters.set(name, *value).is_none() {
                self.diagnostics
                    .translated
                    .record("counter-set: not applied, past the live-counter limit");
            }
        }
    }
}
