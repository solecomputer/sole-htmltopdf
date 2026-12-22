#[path = "acquire/assets.rs"]
mod assets;
#[path = "acquire/contracts.rs"]
mod contracts;
#[path = "acquire/core.rs"]
mod core;
#[path = "acquire/geometry.rs"]
mod geometry;
#[path = "acquire/source.rs"]
mod source;

pub(crate) use contracts::{AssetId, Assets, Skipped, World};
pub(crate) use core::{resolve_markers, resolve_tree};
