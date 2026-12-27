#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TabSize(u8);

impl TabSize {
    pub(crate) const INITIAL: Self = Self(8);

    pub(crate) const MOST: u8 = 64;

    #[must_use]
    pub(crate) fn try_new(columns: u32) -> Option<Self> {
        u8::try_from(columns)
            .ok()
            .filter(|columns| *columns <= Self::MOST)
            .map(Self)
    }

    #[must_use]
    pub(crate) fn columns(self) -> usize {
        usize::from(self.0)
    }
}

impl Default for TabSize {
    fn default() -> Self {
        Self::INITIAL
    }
}
