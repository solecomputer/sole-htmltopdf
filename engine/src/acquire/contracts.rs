pub(crate) use super::assets::{AssetId, Assets, Skipped, resolver};

pub(crate) use super::geometry::{
    World, resolve_markers as populate_markers, resolve_tree as populate_images,
};

pub(crate) use super::source::{Source, parse_source, source_fits};
pub(crate) use crate::contracts::Error;

#[derive(Debug, Clone, Copy)]
pub(crate) struct UsedImageSize {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) scale: f32,
}

pub(crate) trait ImageAcquisition {
    fn resolve(
        &mut self,
        src: &str,
        host: &dyn crate::contracts::RenderHost,
        base: Option<&std::path::Path>,
    );

    #[must_use = "the outcome decides drawing or the named fallback"]
    fn outcome(
        &self,
        src: &str,
        base: Option<&std::path::Path>,
    ) -> Option<Result<AssetId, Skipped>>;

    #[must_use = "a missing admitted image must be handled"]
    fn image(&self, id: AssetId) -> Option<&crate::contracts::Embeddable>;
}
