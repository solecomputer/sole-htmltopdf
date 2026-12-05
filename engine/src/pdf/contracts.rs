use crate::contracts::{PdfBytes, Rgb, Warning};

pub(crate) struct Written {
    pub(crate) pdf: PdfBytes,
    pub(crate) warnings: Vec<Warning>,
}

#[derive(Debug)]
pub(crate) struct DocumentDisplay<'a> {
    pub(crate) occurrence: std::num::NonZeroUsize,
    pub(crate) list: crate::contracts::DisplayList,
    pub(crate) assets: DocumentAssets<'a>,
}

#[derive(Debug)]
pub(crate) enum DocumentAssets<'a> {
    Borrowed(&'a crate::contracts::Assets),
    Owned(Box<crate::contracts::Assets>),
}

impl DocumentAssets<'_> {
    #[must_use]
    pub(crate) fn as_assets(&self) -> &crate::contracts::Assets {
        match self {
            Self::Borrowed(assets) => assets,
            Self::Owned(assets) => assets,
        }
    }
}

#[derive(Debug)]
pub(crate) struct DocumentDisplays<'a> {
    pub(crate) first: DocumentDisplay<'a>,
    pub(crate) rest: Vec<DocumentDisplay<'a>>,
}

#[derive(Debug)]
pub(crate) struct DocumentWrite {
    pub(crate) occurrence: std::num::NonZeroUsize,
    pub(crate) warnings: Vec<Warning>,
}

#[derive(Debug)]
pub(crate) struct JoinedWritten {
    pub(crate) pdf: PdfBytes,
    pub(crate) documents: Vec<DocumentWrite>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Gray(f32);

impl Gray {
    const RED_WEIGHT: f32 = 0.30;

    const GREEN_WEIGHT: f32 = 0.59;

    const BLUE_WEIGHT: f32 = 0.11;

    #[must_use]
    pub(crate) fn from_rgb(colour: Rgb) -> Self {
        let (red, green, blue) = colour.channels();
        if red.to_bits() == green.to_bits() && green.to_bits() == blue.to_bits() {
            Self(red)
        } else {
            Self(
                (Self::RED_WEIGHT * red + Self::GREEN_WEIGHT * green + Self::BLUE_WEIGHT * blue)
                    .clamp(0.0, 1.0),
            )
        }
    }

    #[must_use]
    pub(crate) const fn get(self) -> f32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Paint {
    Original(Rgb),
    Grayscale(Gray),
}
