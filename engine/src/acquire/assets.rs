use super::contracts::{Error, ImageAcquisition, Source, parse_source, source_fits};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AssetId(usize);

impl AssetId {
    #[must_use]
    pub(crate) const fn index(self) -> usize {
        self.0
    }

    pub(crate) const fn from_index(index: usize) -> Self {
        Self(index)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Assets {
    pub(crate) fonts: crate::font::FontTable,
    entries: Vec<crate::image::Embeddable>,

    by_source: Vec<(String, AssetId)>,

    pub(crate) images: crate::contracts::ImageAllowance,

    refused: Vec<(String, Skipped)>,

    profiles_ignored: usize,
}

pub(crate) const MAX_IMAGES: usize = 20;

pub(crate) const MAX_IMAGE_ATTEMPTS: usize = MAX_IMAGES * 4;

pub(crate) const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;

pub(crate) const MAX_TOTAL_IMAGE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Skipped {
    Denied,

    OutsideRoot,

    NoBase,
    NotFound,
    TooLarge,
    Unreadable,

    Disabled,

    EscapesDirectory,

    OverBudget,

    Refused(&'static str),
}

impl Assets {
    pub(crate) fn set_fonts(&mut self, fonts: crate::font::FontTable) {
        self.fonts = fonts;
    }

    #[must_use]
    pub(crate) const fn profiles_ignored(&self) -> usize {
        self.profiles_ignored
    }

    #[must_use]
    pub(crate) fn get(&self, id: AssetId) -> Option<&crate::image::Embeddable> {
        self.entries.get(id.0)
    }
}

#[derive(Debug)]
struct Resolver<'a> {
    table: &'a mut Assets,
}

#[must_use]
pub(crate) fn resolver(table: &mut Assets) -> impl ImageAcquisition + '_ {
    Resolver { table }
}

impl ImageAcquisition for Resolver<'_> {
    fn resolve(
        &mut self,
        src: &str,
        host: &dyn crate::contracts::RenderHost,
        base: Option<&std::path::Path>,
    ) {
        let outcome = self.resolve_once(src, host, base);
        if let Err(cause) = outcome {
            self.table.refused.push((src.to_owned(), cause));
        }
    }

    fn outcome(&self, src: &str) -> Option<Result<AssetId, Skipped>> {
        self.table
            .by_source
            .iter()
            .find(|(seen, _)| seen == src)
            .map(|(_, id)| Ok(*id))
            .or_else(|| {
                self.table
                    .refused
                    .iter()
                    .find(|(seen, _)| seen == src)
                    .map(|(_, cause)| Err(*cause))
            })
    }

    fn image(&self, id: AssetId) -> Option<&crate::contracts::Embeddable> {
        self.table.get(id)
    }
}

impl Resolver<'_> {
    #[must_use = "the acquired handle or refusal must be retained"]
    fn resolve_once(
        &mut self,
        src: &str,
        host: &dyn crate::contracts::RenderHost,
        base: Option<&std::path::Path>,
    ) -> Result<AssetId, Skipped> {
        if let Some((_, id)) = self.table.by_source.iter().find(|(seen, _)| seen == src) {
            return Ok(*id);
        }

        if let Some((_, cause)) = self.table.refused.iter().find(|(seen, _)| seen == src) {
            return Err(*cause);
        }

        self.table.images.work = self.table.images.work.saturating_add(1);

        if self.table.images.work > MAX_IMAGE_ATTEMPTS {
            return Err(Skipped::OverBudget);
        }

        if self.table.images.accepted >= MAX_IMAGES
            || self.table.images.charged >= MAX_TOTAL_IMAGE_BYTES
        {
            return Err(Skipped::OverBudget);
        }
        match self.table.images.admission {
            crate::contracts::ImageAdmission::Fragment => {}
            crate::contracts::ImageAdmission::CompleteDocuments => {
                let room = MAX_IMAGE_BYTES
                    .min(MAX_TOTAL_IMAGE_BYTES.saturating_sub(self.table.images.charged));
                if !source_fits(src, room) {
                    return Err(Skipped::OverBudget);
                }
            }
        }
        let source = parse_source(src).map_err(|error| refusal_of(&error))?;
        let bytes = match source {
            Source::Inline { bytes, .. } => bytes,
            Source::Relative(path) => {
                let base = base.ok_or(Skipped::NoBase)?;

                let resolved =
                    crate::contracts::confine(base, &path).ok_or(Skipped::EscapesDirectory)?;
                let room = MAX_IMAGE_BYTES
                    .min(MAX_TOTAL_IMAGE_BYTES.saturating_sub(self.table.images.charged));
                match host.read_file(&resolved, room, crate::contracts::Requester::Document) {
                    Ok(bytes) => bytes,
                    Err(
                        crate::contracts::HostError::Denied { .. }
                        | crate::contracts::HostError::AccessDisabled { .. },
                    ) => return Err(Skipped::Denied),
                    Err(crate::contracts::HostError::OutsideRoot { .. }) => {
                        return Err(Skipped::OutsideRoot);
                    }
                    Err(crate::contracts::HostError::NotFound { .. }) => {
                        return Err(Skipped::NotFound);
                    }
                    Err(crate::contracts::HostError::TooLarge { .. }) => {
                        self.table.images.charged = self.table.images.charged.saturating_add(room);
                        return Err(Skipped::TooLarge);
                    }
                    Err(crate::contracts::HostError::UnverifiableScope { .. }) => {
                        return Err(Skipped::Refused(
                            "the host could not verify the resource's document scope",
                        ));
                    }
                    Err(crate::contracts::HostError::Unreadable { .. }) => {
                        return Err(Skipped::Unreadable);
                    }
                }
            }
        };
        if bytes.len() > MAX_IMAGE_BYTES
            || self.table.images.charged.saturating_add(bytes.len()) > MAX_TOTAL_IMAGE_BYTES
        {
            self.table.images.charged = self.table.images.charged.saturating_add(bytes.len());
            return Err(Skipped::OverBudget);
        }
        self.table.images.charged = self.table.images.charged.saturating_add(bytes.len());

        let embeddable = if bytes.get(..2) == Some(&[0xFF, 0xD8][..]) {
            crate::image::read_jpeg(&bytes)
        } else {
            crate::image::read_png(&bytes)
        }
        .map_err(|error| refusal_of(&error))?;

        Ok(self.insert(src.to_owned(), embeddable))
    }

    fn insert(&mut self, src: String, image: crate::image::Embeddable) -> AssetId {
        let existing = self.table.entries.iter().position(|held| {
            held.width() == image.width()
                && held.height() == image.height()
                && held.colour() == image.colour()
                && held.payload() == image.payload()
                && held.bytes() == image.bytes()
        });
        let id = if let Some(index) = existing {
            AssetId(index)
        } else {
            if image.profile_ignored() {
                self.table.profiles_ignored = self.table.profiles_ignored.saturating_add(1);
            }
            self.table.images.accepted = self.table.images.accepted.saturating_add(1);
            self.table.entries.push(image);
            AssetId(self.table.entries.len().saturating_sub(1))
        };
        self.table.by_source.push((src, id));
        id
    }
}

fn refusal_of(error: &Error) -> Skipped {
    if let Error::ImageRefused { what } = error {
        return Skipped::Refused(what);
    }

    debug_assert!(
        false,
        "an image reader returned a non-refusal error: {error:?}"
    );
    Skipped::Refused("the image reader failed in a way it does not have a name for")
}
