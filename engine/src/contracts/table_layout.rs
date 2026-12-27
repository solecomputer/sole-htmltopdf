#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TableLayout {
    #[default]
    Auto,
    Fixed,
}
