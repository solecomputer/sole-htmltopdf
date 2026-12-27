use std::sync::Arc;

pub(crate) const MAX_PAIRS: usize = 8;

pub(crate) const MAX_MARK_BYTES: usize = 16;

const DEFAULT_PAIRS: [(&str, &str); 2] = [("\u{201c}", "\u{201d}"), ("\u{2018}", "\u{2019}")];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Quotes {
    #[default]
    Auto,

    None,

    Pairs(Arc<[(Arc<str>, Arc<str>)]>),
}

impl Quotes {
    pub(crate) fn pair_at(&self, depth: usize) -> Option<(&str, &str)> {
        match self {
            Self::None => None,
            Self::Auto => {
                let last = DEFAULT_PAIRS.len().saturating_sub(1);
                DEFAULT_PAIRS.get(depth.min(last)).copied()
            }
            Self::Pairs(pairs) => {
                let last = pairs.len().saturating_sub(1);
                pairs
                    .get(depth.min(last))
                    .map(|(open, close)| (open.as_ref(), close.as_ref()))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuoteKind {
    Open,
    Close,

    NoOpen,

    NoClose,
}
