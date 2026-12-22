use super::{Band, FlowBand, FlowFragment, FlowImage, FlowLink, FlowMark, FlowUnit};
use crate::contracts::{Error, Length};

impl FlowLink {
    #[must_use = "the moved link is the only copy; keep it with its unit"]
    pub(crate) fn translated(mut self, dx: f32, dy: f32) -> Result<Self, Error> {
        self.x = Length::try_new(self.x.get() + dx, "moving a link across a column")?;
        self.y = Length::try_new(self.y.get() + dy, "moving a link down its flow")?;
        Ok(self)
    }
}

impl FlowMark {
    #[must_use = "the moved mark is the only copy; keep it with its unit"]
    pub(crate) fn translated(mut self, dx: f32, dy: f32) -> Result<Self, Error> {
        self.x = Length::try_new(self.x.get() + dx, "moving a fragment mark across a column")?;
        self.y = Length::try_new(self.y.get() + dy, "moving a fragment mark down its flow")?;
        Ok(self)
    }
}

#[must_use = "the moved band is the only copy; keep it with its unit"]
fn translated_band(band: Band, dx: f32) -> Result<Band, Error> {
    Ok(match band {
        Band::Canvas => Band::Canvas,
        Band::Painted {
            colour,
            left,
            width,
        } => Band::Painted {
            colour,
            left: Length::try_new(left.get() + dx, "moving a painted band across a column")?,
            width,
        },
    })
}

impl FlowUnit {
    #[must_use = "the moved unit is the only copy; keep it in its column"]
    pub(crate) fn translated(self, dx: f32, dy: f32) -> Result<Self, Error> {
        let Self {
            kind,
            top,
            height,
            band,
            nested,
            fragments,
            images,
            vectors,
            links,
            marks,
            baseline,
        } = self;
        Ok(Self {
            kind,
            top: Length::try_new(top.get() + dy, "moving a unit down its flow")?,
            height,
            band: translated_band(band, dx)?,

            baseline: baseline
                .map(|line| {
                    Length::try_new(line.get() + dy, "moving a line's baseline down its flow")
                })
                .transpose()?,
            nested: nested
                .into_iter()
                .map(|inherited| {
                    Ok(FlowBand {
                        top: Length::try_new(
                            inherited.top.get() + dy,
                            "moving an inherited band down its flow",
                        )?,
                        left: Length::try_new(
                            inherited.left.get() + dx,
                            "moving an inherited band across a column",
                        )?,
                        ..inherited
                    })
                })
                .collect::<Result<Vec<_>, Error>>()?,
            fragments: fragments
                .into_iter()
                .map(|fragment| {
                    Ok(FlowFragment {
                        x: Length::try_new(
                            fragment.x.get() + dx,
                            "moving a fragment across a column",
                        )?,
                        y: Length::try_new(
                            fragment.y.get() + dy,
                            "moving a fragment down its flow",
                        )?,
                        ..fragment
                    })
                })
                .collect::<Result<Vec<_>, Error>>()?,

            images: images
                .into_iter()
                .map(|image| {
                    Ok(FlowImage {
                        x: Length::try_new(image.x.get() + dx, "moving an image across a column")?,
                        y: Length::try_new(image.y.get() + dy, "moving an image down its flow")?,
                        ..image
                    })
                })
                .collect::<Result<Vec<_>, Error>>()?,

            vectors: vectors
                .into_iter()
                .map(|vector| vector.translated(dx, dy))
                .collect::<Result<Vec<_>, Error>>()?,
            links: links
                .into_iter()
                .map(|link| link.translated(dx, dy))
                .collect::<Result<Vec<_>, Error>>()?,
            marks: marks
                .into_iter()
                .map(|mark| mark.translated(dx, dy))
                .collect::<Result<Vec<_>, Error>>()?,
        })
    }
}
