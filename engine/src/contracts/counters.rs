use std::sync::Arc;

const MAX_NAME_BYTES: usize = 64;

pub(crate) const MAX_NAMES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CounterName(Arc<str>);

impl CounterName {
    #[must_use]
    pub(crate) fn try_new(word: &str) -> Option<Self> {
        let reserved = [
            "none",
            "default",
            "inherit",
            "initial",
            "unset",
            "revert",
            "revert-layer",
        ]
        .iter()
        .any(|keyword| word.eq_ignore_ascii_case(keyword));
        (!word.is_empty() && word.len() <= MAX_NAME_BYTES && !reserved)
            .then(|| Self(Arc::from(word)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct CounterOps {
    pub(crate) reset: Vec<(CounterName, i32)>,
    pub(crate) increment: Vec<(CounterName, i32)>,
    pub(crate) set: Vec<(CounterName, i32)>,
}

impl CounterOps {
    pub(crate) fn is_empty(&self) -> bool {
        self.reset.is_empty() && self.increment.is_empty() && self.set.is_empty()
    }
}
