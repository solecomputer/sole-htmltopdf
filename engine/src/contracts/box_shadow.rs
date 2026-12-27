use super::{Rgb, ShadowInk, Spacing};

pub(crate) const MOST_SHADOWS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxShadowSpec {
    pub(crate) dx: Spacing,
    pub(crate) dy: Spacing,

    pub(crate) blur: Spacing,
    pub(crate) spread: Spacing,
    pub(crate) ink: ShadowInk,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct UsedShadow {
    pub(crate) dx: f32,
    pub(crate) dy: f32,
    pub(crate) blur: f32,
    pub(crate) spread: f32,
    pub(crate) ink: Rgb,

    pub(crate) alpha: f32,
}
