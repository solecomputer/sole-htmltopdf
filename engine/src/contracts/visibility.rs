#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Visibility {
    #[default]
    Visible,
    Hidden,

    Collapse,
}

impl Visibility {
    #[must_use]
    pub(crate) const fn paints(self) -> bool {
        match self {
            Self::Visible => true,
            Self::Hidden | Self::Collapse => false,
        }
    }
}
