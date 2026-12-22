use crate::contracts::{FontSize, Length, Width};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Intrinsic {
    width: f32,
    height: f32,

    acquired_scale: f32,
}

impl Intrinsic {
    #[must_use]
    pub(crate) fn new(width: f32, height: f32, acquired_scale: f32) -> Self {
        Self {
            width,
            height,
            acquired_scale,
        }
    }

    #[must_use]
    pub(crate) fn ratio(self) -> f32 {
        self.height / self.width.max(f32::EPSILON)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SizeRequest {
    width: Width,
    max_width: Width,

    font_size: FontSize,
}

impl SizeRequest {
    #[must_use]
    pub(crate) fn new(width: Width, max_width: Width, font_size: FontSize) -> Self {
        Self {
            width,
            max_width,
            font_size,
        }
    }

    #[must_use]
    pub(crate) fn preferred_width(self, natural: f32) -> f32 {
        let width = self.fixed(self.width).unwrap_or(natural);
        self.fixed(self.max_width)
            .map_or(width, |cap| width.min(cap))
    }

    #[must_use]
    pub(crate) fn width_request(self) -> Width {
        self.width
    }

    #[must_use]
    pub(crate) fn max_width_request(self) -> Width {
        self.max_width
    }

    fn fixed(self, width: Width) -> Option<f32> {
        match width {
            Width::Fixed(spacing) => spacing.resolve(self.font_size).ok().map(Length::get),
            Width::Auto | Width::Percent(_) => None,
        }
    }

    fn share(self, width: Width, available: f32) -> Option<f32> {
        match width {
            Width::Percent(fraction) => Some(fraction * available),
            Width::Auto | Width::Fixed(_) => self.fixed(width),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Fitted {
    width: f32,
    height: f32,
    scale: f32,
    band_limited: bool,
}

impl Fitted {
    #[must_use]
    pub(crate) fn width(self) -> f32 {
        self.width
    }

    #[must_use]
    pub(crate) fn height(self) -> f32 {
        self.height
    }

    #[must_use]
    pub(crate) fn scale(self) -> f32 {
        self.scale
    }

    #[must_use]
    pub(crate) fn band_limited(self) -> bool {
        self.band_limited
    }
}

#[must_use]
pub(crate) fn fit(
    intrinsic: Intrinsic,
    request: SizeRequest,
    available: f32,
    tallest: f32,
) -> Fitted {
    let requested = intrinsic.width / intrinsic.acquired_scale.max(f32::EPSILON);
    let styled = request.share(request.width, available);
    let cap = request
        .share(request.max_width, available)
        .filter(|cap| *cap < styled.unwrap_or(requested));

    let (width, height, before) = match cap.or(styled) {
        Some(width) => (width, width * intrinsic.ratio(), 1.0),
        None => (intrinsic.width, intrinsic.height, intrinsic.acquired_scale),
    };
    let mut fitted = 1.0_f32;
    if available > 0.0 {
        fitted = fitted.min(available / width.max(f32::EPSILON));
    }
    let by_width = fitted;
    if tallest > 0.0 {
        fitted = fitted.min(tallest / height.max(f32::EPSILON));
    }

    if fitted > 0.9999 {
        fitted = 1.0;
    }

    Fitted {
        width: width * fitted,
        height: height * fitted,
        scale: before * fitted,
        band_limited: fitted < 1.0 && fitted < by_width,
    }
}
