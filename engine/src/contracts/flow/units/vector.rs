use std::sync::Arc;

use crate::contracts::{Error, Length, Rgb};

#[derive(Debug, PartialEq)]
pub struct VectorGraphic {
    width: Length,
    height: Length,
    view: Option<ViewBox>,
    shapes: Vec<VectorShape>,
}

fn is_positive(value: f32) -> bool {
    value.is_finite() && value > 0.0
}

const MAX_VECTOR_MAGNITUDE: f32 = 1e15;

const MIN_VIEW_EXTENT: f32 = 1e-12;

fn bounded(value: f32, context: &'static str) -> Result<Length, Error> {
    let length = Length::try_new(value, context)?;
    if length.get().abs() > MAX_VECTOR_MAGNITUDE {
        return Err(Error::InvariantBroken { context });
    }
    Ok(length)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    x: Length,
    y: Length,
}

impl Point {
    #[must_use = "a refused point must reach its caller"]
    pub(crate) fn try_new(x: f32, y: f32) -> Result<Self, Error> {
        Ok(Self {
            x: bounded(
                x,
                "a vector point's x is not finite or beyond the magnitude ceiling",
            )?,
            y: bounded(
                y,
                "a vector point's y is not finite or beyond the magnitude ceiling",
            )?,
        })
    }

    #[must_use]
    pub(crate) fn x(self) -> f32 {
        self.x.get()
    }

    #[must_use]
    pub(crate) fn y(self) -> f32 {
        self.y.get()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PathSegment {
    Move(Point),
    Line(Point),
    Cubic(Point, Point, Point),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineCap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineJoin {
    Miter,
    Round,
    Bevel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct VectorStroke {
    width: Length,
    colour: Rgb,
    cap: LineCap,
    join: LineJoin,
    miter_limit: Length,
}

impl VectorStroke {
    #[must_use = "a refused stroke must reach its caller"]
    pub(crate) fn try_new(
        width: f32,
        colour: Rgb,
        cap: LineCap,
        join: LineJoin,
        miter_limit: f32,
    ) -> Result<Self, Error> {
        if !(is_positive(width) && miter_limit.is_finite() && miter_limit >= 1.0) {
            return Err(Error::InvariantBroken {
                context: "a vector stroke's width must be positive and its miter limit at least 1",
            });
        }
        Ok(Self {
            width: bounded(
                width,
                "a vector stroke's width is beyond the magnitude ceiling",
            )?,
            colour,
            cap,
            join,
            miter_limit: Length::try_new(miter_limit, "a vector stroke's miter limit")?,
        })
    }

    #[must_use]
    pub(crate) fn width(&self) -> f32 {
        self.width.get()
    }

    #[must_use]
    pub(crate) fn colour(&self) -> Rgb {
        self.colour
    }

    #[must_use]
    pub(crate) fn cap(&self) -> LineCap {
        self.cap
    }

    #[must_use]
    pub(crate) fn join(&self) -> LineJoin {
        self.join
    }

    #[must_use]
    pub(crate) fn miter_limit(&self) -> f32 {
        self.miter_limit.get()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VectorShape {
    segments: Vec<PathSegment>,
    fill: Option<Rgb>,
    stroke: Option<VectorStroke>,
    even_odd: bool,
}

impl VectorShape {
    #[must_use = "a refused shape must reach its caller"]
    pub(crate) fn try_new(
        segments: Vec<PathSegment>,
        fill: Option<Rgb>,
        stroke: Option<VectorStroke>,
        even_odd: bool,
    ) -> Result<Self, Error> {
        match segments.first() {
            Some(PathSegment::Move(_)) => Ok(Self {
                segments,
                fill,
                stroke,
                even_odd,
            }),
            Some(PathSegment::Line(_) | PathSegment::Cubic(..) | PathSegment::Close) | None => {
                Err(Error::InvariantBroken {
                    context: "a vector shape must begin with a move",
                })
            }
        }
    }

    #[must_use]
    pub(crate) fn segments(&self) -> &[PathSegment] {
        &self.segments
    }

    #[must_use]
    pub(crate) fn fill(&self) -> Option<Rgb> {
        self.fill
    }

    #[must_use]
    pub(crate) fn stroke(&self) -> Option<VectorStroke> {
        self.stroke
    }

    #[must_use]
    pub(crate) fn even_odd(&self) -> bool {
        self.even_odd
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ViewBox {
    min_x: Length,
    min_y: Length,
    width: Length,
    height: Length,
}

impl ViewBox {
    #[must_use = "a refused view box must reach its caller"]
    pub(crate) fn try_new(min_x: f32, min_y: f32, width: f32, height: f32) -> Result<Self, Error> {
        let extent_ok = |value: f32| is_positive(value) && value >= MIN_VIEW_EXTENT;
        if !extent_ok(width) || !extent_ok(height) {
            return Err(Error::InvariantBroken {
                context: "a view box must have a positive width and height, each at least the minimum extent",
            });
        }
        Ok(Self {
            min_x: bounded(
                min_x,
                "a view box's left edge is not finite or beyond the magnitude ceiling",
            )?,
            min_y: bounded(
                min_y,
                "a view box's top edge is not finite or beyond the magnitude ceiling",
            )?,
            width: bounded(width, "a view box's width is beyond the magnitude ceiling")?,
            height: bounded(
                height,
                "a view box's height is beyond the magnitude ceiling",
            )?,
        })
    }

    #[must_use]
    pub(crate) fn min_x(&self) -> f32 {
        self.min_x.get()
    }

    #[must_use]
    pub(crate) fn min_y(&self) -> f32 {
        self.min_y.get()
    }

    #[must_use]
    pub(crate) fn width(&self) -> f32 {
        self.width.get()
    }

    #[must_use]
    pub(crate) fn height(&self) -> f32 {
        self.height.get()
    }
}

impl VectorGraphic {
    #[must_use = "a refused graphic must reach its caller"]
    pub(crate) fn drawn(
        width: f32,
        height: f32,
        view: Option<ViewBox>,
        shapes: Vec<VectorShape>,
    ) -> Result<Self, Error> {
        if !is_positive(width) || !is_positive(height) {
            return Err(Error::InvariantBroken {
                context: "a vector graphic's intrinsic size must be positive",
            });
        }
        Ok(Self {
            width: bounded(
                width,
                "a vector graphic's intrinsic width is beyond the magnitude ceiling",
            )?,
            height: bounded(
                height,
                "a vector graphic's intrinsic height is beyond the magnitude ceiling",
            )?,
            view,
            shapes,
        })
    }

    #[must_use]
    pub(crate) fn view(&self) -> Option<ViewBox> {
        self.view
    }

    #[must_use]
    pub(crate) fn shapes(&self) -> &[VectorShape] {
        &self.shapes
    }

    #[must_use]
    pub(crate) fn width(&self) -> f32 {
        self.width.get()
    }

    #[must_use]
    pub(crate) fn height(&self) -> f32 {
        self.height.get()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FlowVector {
    pub(crate) graphic: Arc<VectorGraphic>,
    pub(crate) x: Length,
    pub(crate) y: Length,
    pub(crate) width: Length,
    pub(crate) height: Length,
    pub(crate) opacity: crate::contracts::Opacity,
}

impl FlowVector {
    #[must_use = "a refused placement must reach its caller"]
    pub(crate) fn try_new(
        graphic: Arc<VectorGraphic>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        opacity: crate::contracts::Opacity,
    ) -> Result<Self, Error> {
        let vector = Self {
            graphic,
            x: Length::try_new(x, "a vector's left edge")?,
            y: Length::try_new(y, "a vector's top")?,
            width: bounded(width, "a vector's used width")?,
            height: bounded(height, "a vector's used height")?,
            opacity,
        };
        vector.check_view_origin()?;
        Ok(vector)
    }

    fn check_view_origin(&self) -> Result<(), Error> {
        let Some(view) = self.graphic.view() else {
            return Ok(());
        };
        let scale = (self.width.get() / view.width()).min(self.height.get() / view.height());
        let shifts = [scale * view.min_x(), scale * view.min_y()];
        if shifts
            .iter()
            .all(|shift| shift.abs() <= MAX_VECTOR_MAGNITUDE)
        {
            Ok(())
        } else {
            Err(Error::InvariantBroken {
                context: "a vector's view origin, placed",
            })
        }
    }

    #[must_use = "the moved vector is the only copy; keep it with its unit"]
    pub(crate) fn translated(mut self, dx: f32, dy: f32) -> Result<Self, Error> {
        self.x = Length::try_new(self.x.get() + dx, "moving a vector across a column")?;
        self.y = Length::try_new(self.y.get() + dy, "moving a vector down its flow")?;
        Ok(self)
    }
}
