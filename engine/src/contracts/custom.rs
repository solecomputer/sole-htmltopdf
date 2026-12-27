use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CustomName(Arc<str>);

impl CustomName {
    const LEAST_BYTES: usize = 3;

    const MOST_BYTES: usize = 256;

    #[must_use]
    pub(crate) fn try_new(text: &str) -> Option<Self> {
        let fits = (Self::LEAST_BYTES..=Self::MOST_BYTES).contains(&text.len());
        (fits && text.starts_with("--")).then(|| Self(Arc::from(text)))
    }

    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CustomValue {
    Text(Arc<str>),
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Resolved {
    Value(Arc<str>),
    Invalid,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Env {
    own: BTreeMap<CustomName, Resolved>,
    parent: Option<Arc<Env>>,

    sealed: bool,
}

static INVALID: Resolved = Resolved::Invalid;

impl Env {
    #[must_use]
    pub(crate) fn new(own: BTreeMap<CustomName, Resolved>, parent: Option<Arc<Env>>) -> Self {
        Self {
            own,
            parent,
            sealed: false,
        }
    }

    #[must_use]
    pub(crate) fn sealed(parent: Option<Arc<Env>>) -> Self {
        Self {
            own: BTreeMap::new(),
            parent,
            sealed: true,
        }
    }

    #[must_use]
    pub(crate) fn lookup(&self, name: &CustomName) -> Option<&Resolved> {
        let mut env = self;
        loop {
            if let Some(found) = env.own.get(name) {
                return Some(found);
            }
            if env.sealed {
                return Some(&INVALID);
            }
            env = env.parent.as_deref()?;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeferredDeclaration {
    pub(crate) name: String,

    pub(crate) text: Arc<str>,

    pub(crate) base: Option<Arc<std::path::Path>>,
}
