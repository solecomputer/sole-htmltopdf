mod colour;
mod contracts;
mod core;

pub(crate) use contracts::{
    DocumentAssets, DocumentDisplay, DocumentDisplays, JoinedWritten, Written,
};
pub(crate) use core::{write, write_documents};
