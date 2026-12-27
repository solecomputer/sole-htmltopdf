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
    object_fit: crate::contracts::ObjectFit,
    position: crate::contracts::ObjectPosition,

    used: (f32, f32),

    scale: f32,

    band_limited: bool,

    lift: (f32, Option<f32>),

    ink: bool,

    opacity: crate::contracts::Opacity,
}

impl Picture {
    #[must_use]
    pub(crate) fn new(
        image: PlacedImage,
        link: Option<LinkTarget>,
        width: Width,
        max_width: Width,
        picture_style: crate::contracts::PictureStyle,
        font_size: FontSize,
    ) -> Self {
        Self::of(
            Source::Image(image),
            link,
            width,
            max_width,
            picture_style,
            font_size,
        )
    }

    #[must_use]
    pub(crate) fn vector(
        graphic: Arc<VectorGraphic>,
        link: Option<LinkTarget>,
        width: Width,
        max_width: Width,
        picture_style: crate::contracts::PictureStyle,
        font_size: FontSize,
    ) -> Self {
        Self::of(
            Source::Vector(graphic),
            link,
            width,
            max_width,
            picture_style,
            font_size,
        )
    }

    #[must_use]
    fn of(
        source: Source,
        link: Option<LinkTarget>,
        width: Width,
        max_width: Width,
        picture_style: crate::contracts::PictureStyle,
        font_size: FontSize,
    ) -> Self {
        let (natural_width, natural_height, acquired_scale) = natural(&source);

        let request =
            SizeRequest::new(width, max_width, font_size).with_heights(picture_style.heights);
        let intrinsic = Intrinsic::new(natural_width, natural_height, acquired_scale);

        let used = if request.asks_for_height() {
            let roomy = replaced::fit(intrinsic, request, 0.0, 0.0);
            (roomy.width(), roomy.height())
        } else {
            let preferred = request.preferred_width(natural_width);
            (preferred, preferred * intrinsic.ratio())
        };
        Self {
            source,
            link,
            request,
            object_fit: picture_style.fit,
            position: picture_style.position,
            used,
            scale: acquired_scale,
            band_limited: false,
            lift: (0.0, None),
            ink: true,
            opacity: crate::contracts::Opacity::ONE,
        }
    }

    #[must_use]
    pub(crate) fn lifted(mut self, raise: f32, middle: Option<f32>) -> Self {
        self.lift = (raise, middle);
        self
    }

    #[must_use]
    pub(crate) fn seen(mut self, marks: &crate::contracts::TextMarks) -> Self {
        self.ink = marks.paints();
        self.opacity = marks.opacity();
        self
    }

    #[must_use]
    pub(crate) const fn is_seen(&self) -> bool {
        self.ink
    }

    #[must_use]
    pub(crate) fn is_lifted(&self) -> bool {
        self.lift.0 != 0.0 || self.lift.1.is_some()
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
                let (width, height, scale) = natural(&self.source);
                self.request
                    .roomy_width(Intrinsic::new(width, height, scale))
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

    #[must_use]
    fn paint_size(&self) -> (f32, f32) {
        use crate::contracts::ObjectFit;
        let (w, h) = match &self.source {
            Source::Image(image) => image.natural,

            Source::Vector(graphic) => (
                graphic.width() * crate::contracts::POINTS_PER_PIXEL,
                graphic.height() * crate::contracts::POINTS_PER_PIXEL,
            ),
        };
        let (width, height) = self.used;
        if w <= 0.0 || h <= 0.0 || width <= 0.0 || height <= 0.0 {
            return self.used;
        }
        let contain = (width / w).min(height / h);
        let factor = match self.object_fit {
            ObjectFit::Fill => return self.used,
            ObjectFit::Contain => contain,
            ObjectFit::ScaleDown => contain.min(1.0),
        };
        ((w * factor).min(width), (h * factor).min(height))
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
        let (ink_width, ink_height) = self.paint_size();

        let (dx, dy) = self
            .position
            .offset(self.used.0 - ink_width, self.used.1 - ink_height);
        let ink_x = x + dx;
        let ink_y = y + dy;
        let drawn = match &self.source {
            Source::Image(image) => DrawnPicture::Image(FlowImage {
                asset: image.asset,
                x: Length::try_new(ink_x, "a picture's ink left")?,
                y: Length::try_new(ink_y, "a picture's ink top")?,
                width: Length::try_new(ink_width, "a picture's ink width")?,
                height: Length::try_new(ink_height, "a picture's ink height")?,
                opacity: self.opacity,
            }),
            Source::Vector(graphic) => DrawnPicture::Vector(FlowVector::try_new(
                Arc::clone(graphic),
                ink_x,
                ink_y,
                ink_width,
                ink_height,
                self.opacity,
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
    if !picture.ink {
        let height = Length::try_new(picture.height(), "a hidden image's height")?;
        sink.units
            .push(FlowUnit::box_anchor(top, height, block.band)?)?;
        *cursor += picture.height();
        return Ok(());
    }
    let (drawn, link) = picture.place(left + offset, *cursor, sink)?;
    let height = Length::try_new(picture.height(), "a picture's box height")?;
    let unit = match drawn {
        DrawnPicture::Image(image) => {
            FlowUnit::image_with_link(top, height, block.band, image, link)?
        }
        DrawnPicture::Vector(vector) => {
            FlowUnit::vector_with_link(top, height, block.band, vector, link)?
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
                    InlinePiece::Image(picture) if !picture.is_lifted() => 1,
                    InlinePiece::Image(_) => 2,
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

    run.marks = run.marks.hidden_if(!picture.ink);
    run.marks.raise = picture.lift.0;
    run.marks.middle = picture.lift.1;
    run.picture = Some(picture);
    run
}

#[must_use]
pub(super) fn make_room<'a>(
    runs: impl Iterator<Item = &'a Run>,
    line_height: f32,
    baseline_offset: f32,
) -> (f32, f32) {
    let (top, bottom) = runs
        .filter_map(|run| run.picture.as_ref().map(|picture| (run, picture)))
        .fold((0.0_f32, 0.0_f32), |(top, bottom), (run, picture)| {
            let lift = run.picture_lift(picture.height());
            (top.max(lift + picture.height()), bottom.min(lift))
        });
    let above = (top - baseline_offset).max(0.0);
    let below = (-bottom - (line_height - baseline_offset)).max(0.0);
    (line_height + above + below, baseline_offset + above)
}
