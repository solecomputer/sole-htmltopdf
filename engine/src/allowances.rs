use std::marker::PhantomData;
use std::num::NonZeroUsize;

#[derive(Debug)]
pub(crate) struct JobAllowances {
    pub(crate) caller: CallerAllowance,
    pub(crate) nodes: Allowance<DomNodes>,
    pub(crate) pages: Allowance<JobPages>,
    pub(crate) fonts: FontAllowance,
    pub(crate) linked: LinkedAllowance,
    pub(crate) images: ImageAllowance,
}

impl JobAllowances {
    #[must_use]
    pub(crate) fn new(input_limit: usize, node_limit: usize) -> Self {
        Self {
            caller: CallerAllowance {
                limit: input_limit,
                remaining: input_limit,
            },
            nodes: Allowance::new(node_limit),
            pages: Allowance::new(crate::contracts::MAX_PAGES),
            fonts: FontAllowance::default(),
            linked: LinkedAllowance::default(),
            images: ImageAllowance::job(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct CallerAllowance {
    limit: usize,
    remaining: usize,
}

impl CallerAllowance {
    #[must_use]
    pub(crate) const fn remaining(&self) -> usize {
        self.remaining
    }

    #[must_use]
    pub(crate) const fn spent(&self) -> usize {
        self.limit - self.remaining
    }

    pub(crate) fn debit(&mut self, bytes: usize) {
        self.remaining = self.remaining.saturating_sub(bytes);
    }
}

#[derive(Debug)]
pub(crate) struct CompletedRanges {
    spans: Vec<DocumentSpan>,
}

#[derive(Debug)]
pub(crate) struct DocumentSpan {
    first: usize,
    count: NonZeroUsize,
    total: NonZeroUsize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct JobPageNumber {
    ordinal: NonZeroUsize,
    total: NonZeroUsize,
}

impl JobPageNumber {
    #[must_use]
    pub(crate) const fn ordinal(&self) -> usize {
        self.ordinal.get()
    }

    #[must_use]
    pub(crate) const fn total(&self) -> usize {
        self.total.get()
    }
}

impl CompletedRanges {
    #[must_use]
    pub(crate) fn try_from_pages<'a>(
        documents: impl IntoIterator<Item = &'a crate::contracts::Pages>,
    ) -> Option<Self> {
        let mut ranges = Vec::new();
        let mut total = 0_usize;
        for pages in documents {
            let count = NonZeroUsize::new(pages.pages.len())?;
            let first = total;
            total = total.checked_add(count.get())?;
            if total > crate::contracts::MAX_PAGES {
                return None;
            }
            ranges.push((first, count));
        }
        let total = NonZeroUsize::new(total)?;
        Some(Self {
            spans: ranges
                .into_iter()
                .map(|(first, count)| DocumentSpan {
                    first,
                    count,
                    total,
                })
                .collect(),
        })
    }

    #[must_use]
    pub(crate) fn get(&self, index: usize) -> Option<&DocumentSpan> {
        self.spans.get(index)
    }
}

impl DocumentSpan {
    #[must_use]
    pub(crate) fn page(
        &self,
        pages: &crate::contracts::Pages,
        index: usize,
    ) -> Option<crate::contracts::JobPageNumber> {
        if pages.pages.len() != self.count.get() || index >= self.count.get() {
            return None;
        }
        Some(JobPageNumber {
            ordinal: NonZeroUsize::new(self.first.checked_add(index)?.checked_add(1)?)?,
            total: self.total,
        })
    }
}

#[derive(Debug)]
pub(crate) enum DomNodes {}

#[derive(Debug)]
pub(crate) enum JobPages {}

#[derive(Debug)]
pub(crate) enum PdfLinks {}

#[derive(Debug)]
pub(crate) enum PdfBookmarks {}

#[derive(Debug)]
pub(crate) enum SubsetBytes {}

#[derive(Debug, Default)]
pub(crate) struct ImageAllowance {
    pub(crate) admission: ImageAdmission,
    pub(crate) accepted: usize,

    pub(crate) charged: usize,

    pub(crate) work: usize,
}

#[derive(Debug, Default)]
pub(crate) enum ImageAdmission {
    #[default]
    Fragment,
    CompleteDocuments,
}

impl ImageAllowance {
    #[must_use]
    pub(crate) fn job() -> Self {
        Self {
            admission: ImageAdmission::CompleteDocuments,
            ..Self::default()
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct FontAllowance {
    pub(crate) faces: usize,
    pub(crate) attempts: usize,
    pub(crate) accepted_bytes: usize,
    pub(crate) shaping: std::sync::Arc<std::sync::Mutex<ShapingBudget>>,
}

#[derive(Debug, Default)]
pub(crate) struct ShapingBudget {
    pub(crate) calls: usize,
    pub(crate) scalars: usize,
    pub(crate) operations: u64,
    pub(crate) capacity_units: u64,
    pub(crate) retained_glyphs: usize,
}

#[derive(Debug, Default)]
pub(crate) struct LinkedAllowance {
    pub(crate) attempts: usize,
    pub(crate) bytes: usize,
}

#[derive(Debug)]
pub(crate) struct Allowance<Unit> {
    remaining: usize,
    unit: PhantomData<fn() -> Unit>,
}

impl<Unit> Allowance<Unit> {
    #[must_use]
    pub(crate) const fn new(remaining: usize) -> Self {
        Self {
            remaining,
            unit: PhantomData,
        }
    }

    #[must_use]
    pub(crate) const fn remaining(&self) -> usize {
        self.remaining
    }

    pub(crate) fn debit(&mut self, observed: usize) {
        self.remaining = self.remaining.saturating_sub(observed);
    }
}
