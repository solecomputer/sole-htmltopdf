use std::sync::Arc;

use super::contracts::{BoxStyle, InlinePiece, Run};
use crate::contracts::{
    Error, FlowImage, FlowLink, FlowUnit, FlowVector, FontSize, Length, LinkTarget, PlacedImage,
    TextAlign, VectorGraphic, Width,
};
use crate::layout::blocks::Collapse;
use crate::layout::replaced::{self, Intrinsic, SizeRequest};

enum Source {
    Image(PlacedImage),
    Vector(Arc<VectorGraphic>),
}

pub(crate) enum DrawnPicture {
    Image(FlowImage),
    Vector(FlowVector),
}

pub(crate) struct Picture {
    source: Source,
    link: Option<LinkTarget>,
    request: SizeRequest,

    used: (f32, f32),

    scale: f32,

    band_limited: bool,
}

impl Picture {
    #[must_use]
    pub(crate) fn new(
        image: PlacedImage,
        link: Option<LinkTarget>,
        width: Width,
        max_width: Width,
        font_size: FontSize,
    ) -> Self {
        Self::of(Source::Image(image), link, width, max_width, font_size)
    }

    #[must_use]
    pub(crate) fn vector(
        graphic: Arc<VectorGraphic>,
        link: Option<LinkTarget>,
        width: Width,
        max_width: Width,
        font_size: FontSize,
    ) -> Self {
        Self::of(Source::Vector(graphic), link, width, max_width, font_size)
    }

    #[must_use]
    fn of(
        source: Source,
        link: Option<LinkTarget>,
        width: Width,
        max_width: Width,
        font_size: FontSize,
    ) -> Self {
        let (natural_width, natural_height, acquired_scale) = natural(&source);

        let request = SizeRequest::new(width, max_width, font_size);
        let intrinsic = Intrinsic::new(natural_width, natural_height, acquired_scale);
        let preferred = request.preferred_width(natural_width);
        Self {
            source,
            link,
            request,
            used: (preferred, preferred * intrinsic.ratio()),
            scale: acquired_scale,
            band_limited: false,
        }
    }

    #[must_use]
    pub(crate) fn width(&self) -> f32 {
        self.used.0
    }

    #[must_use]
    pub(crate) fn height(&self) -> f32 {
        self.used.1
    }

    #[must_use]
    pub(crate) fn minimum_width(&self) -> f32 {
        match (
            self.request.width_request(),
            self.request.max_width_request(),
        ) {
            (Width::Percent(_), _) | (_, Width::Percent(_)) => 0.0,
            (Width::Auto | Width::Fixed(_), Width::Auto | Width::Fixed(_)) => {
                self.request.preferred_width(natural(&self.source).0)
            }
        }
    }

    pub(crate) fn fit(&mut self, available: f32, tallest: f32) {
        let (width, height, acquired_scale) = natural(&self.source);
        let intrinsic = Intrinsic::new(width, height, acquired_scale);
        let fitted = replaced::fit(intrinsic, self.request, available, tallest);
        self.used = (fitted.width(), fitted.height());
        self.scale = fitted.scale();
        self.band_limited = fitted.band_limited();
    }

    pub(crate) fn place(
        &self,
        x: f32,
        y: f32,
        sink: &mut crate::layout::contracts::Sink<'_>,
    ) -> Result<(DrawnPicture, Option<FlowLink>), Error> {
        if self.scale < 1.0 {
            sink.refitted.0 = sink.refitted.0.saturating_add(1);
            if self.scale < sink.refitted.1 {
                sink.refitted.1 = self.scale;
            }
        }
        if self.band_limited {
            sink.limited.pictures = sink.limited.pictures.saturating_add(1);
        }
        let left = Length::try_new(x, "a picture's left edge")?;
        let top = Length::try_new(y, "a picture's top")?;
        let width = Length::try_new(self.used.0, "a picture's used width")?;
        let height = Length::try_new(self.used.1, "a picture's used height")?;
        let drawn = match &self.source {
            Source::Image(image) => DrawnPicture::Image(FlowImage {
                asset: image.asset,
                x: left,
                y: top,
                width,
                height,
            }),
            Source::Vector(graphic) => DrawnPicture::Vector(FlowVector::try_new(
                Arc::clone(graphic),
                x,
                y,
                self.used.0,
                self.used.1,
            )?),
        };
        let link = self
            .link
            .as_ref()
            .and_then(|target| FlowLink::new(target.clone(), left, top, width, height));
        Ok((drawn, link))
    }
}

#[must_use]
fn natural(source: &Source) -> (f32, f32, f32) {
    match source {
        Source::Image(image) => (image.width, image.height, image.acquired_scale),
        Source::Vector(graphic) => (graphic.width(), graphic.height(), 1.0),
    }
}

pub(super) fn emit_alone(
    mut picture: Picture,
    block: &BoxStyle,
    left: f32,
    available: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut crate::layout::contracts::Sink<'_>,
) -> Result<(), Error> {
    pending.flush_into(cursor);
    picture.fit(available, sink.usable.get());
    let offset = match block.text_align {
        TextAlign::Left | TextAlign::Justify => 0.0,
        TextAlign::Right => (available - picture.width()).max(0.0),
        TextAlign::Center => ((available - picture.width()) / 2.0).max(0.0),
    };
    let top = Length::try_new(*cursor, "an image's top")?;
    let (drawn, link) = picture.place(left + offset, *cursor, sink)?;
    let unit = match drawn {
        DrawnPicture::Image(image) => {
            FlowUnit::image_with_link(top, image.height, block.band, image, link)?
        }
        DrawnPicture::Vector(vector) => {
            FlowUnit::vector_with_link(top, vector.height(), block.band, vector, link)?
        }
    };
    sink.units.push(unit)?;
    *cursor += picture.height();
    Ok(())
}

#[must_use]
pub(super) fn alone_on_their_lines(pieces: &[InlinePiece]) -> Vec<bool> {
    pieces
        .split_inclusive(|piece| matches!(piece, InlinePiece::Break))
        .flat_map(|line| {
            let contents: usize = line
                .iter()
                .map(|piece| match piece {
                    InlinePiece::Image(_) => 1,
                    InlinePiece::Run(run) if !run.text.trim_ascii().is_empty() => 2,
                    InlinePiece::Run(_)
                    | InlinePiece::Flex(_)
                    | InlinePiece::InlineBlock(_)
                    | InlinePiece::Break
                    | InlinePiece::Mark(_) => 0,
                })
                .sum();
            std::iter::repeat_n(contents == 1, line.len())
        })
        .collect()
}

#[must_use]
pub(crate) fn run_of(block: &BoxStyle, picture: Picture) -> Run {
    let mut run = Run::of(block, String::new());

    run.link = None;
    run.picture = Some(picture);
    run
}

#[must_use]
pub(super) fn make_room<'a>(
    runs: impl Iterator<Item = &'a Run>,
    line_height: f32,
    baseline_offset: f32,
) -> (f32, f32) {
    let tallest = runs
        .filter_map(|run| run.picture.as_ref())
        .map(Picture::height)
        .fold(0.0_f32, f32::max);
    let above = (tallest - baseline_offset).max(0.0);
    (line_height + above, baseline_offset + above)
}
