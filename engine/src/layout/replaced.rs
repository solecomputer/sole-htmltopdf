use crate::contracts::{FontSize, Length, PictureHeights, Width};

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

    heights: PictureHeights,

    font_size: FontSize,
}

impl SizeRequest {
    #[must_use]
    pub(crate) fn new(width: Width, max_width: Width, font_size: FontSize) -> Self {
        Self {
            width,
            max_width,
            heights: PictureHeights::NONE,
            font_size,
        }
    }

    #[must_use]
    pub(crate) fn with_heights(mut self, heights: PictureHeights) -> Self {
        self.heights = heights;
        self
    }

    #[must_use]
    pub(crate) fn preferred_width(self, natural: f32) -> f32 {
        let width = self.fixed(self.width).unwrap_or(natural);
        self.fixed(self.max_width)
            .map_or(width, |cap| width.min(cap))
    }

    #[must_use]
    pub(crate) fn asks_for_height(self) -> bool {
        self.heights != PictureHeights::NONE
    }

    #[must_use]
    pub(crate) fn roomy_width(self, intrinsic: Intrinsic) -> f32 {
        if self.asks_for_height() {
            fit(intrinsic, self, 0.0, 0.0).width()
        } else {
            self.preferred_width(intrinsic.width)
        }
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
    let spared = intrinsic.acquired_scale.max(f32::EPSILON);
    let (requested_width, requested_height) = (intrinsic.width / spared, intrinsic.height / spared);
    let ratio = intrinsic.ratio();

    let styled_box = match (
        request.share(request.width, available),
        request.fixed(request.heights.height),
    ) {
        (Some(width), Some(height)) => Some((width, height)),
        (Some(width), None) => Some((width, width * ratio)),
        (None, Some(height)) => Some((height / ratio.max(f32::EPSILON), height)),
        (None, None) => None,
    };
    let (mut width, mut height) = styled_box.unwrap_or((requested_width, requested_height));
    let mut restyled = styled_box.is_some();

    let cap_width = request.share(request.max_width, available);
    let cap_height = request.fixed(request.heights.max);
    let mut tightest = 1.0_f32;

    let mut width_bound: Option<f32> = None;
    if let Some(cap) = cap_width.filter(|cap| *cap < width) {
        tightest = cap / width.max(f32::EPSILON);
        width_bound = Some(cap);
    }
    let by_height = cap_height
        .filter(|cap| *cap < height)
        .map(|cap| cap / height.max(f32::EPSILON));
    if let Some(factor) = by_height.filter(|factor| *factor < tightest) {
        tightest = factor;
        width_bound = None;
    }
    if tightest < 1.0 {
        restyled = true;

        height = match (width_bound, request.fixed(request.heights.height)) {
            (Some(cap), None) => cap * ratio,
            (Some(_) | None, _) => height * tightest,
        };
        width = width_bound.unwrap_or(width * tightest);
    }
    if let Some(floor) = request
        .fixed(request.heights.min)
        .filter(|floor| *floor > height)
    {
        let grown = floor / height.max(f32::EPSILON);
        width *= grown;
        height = floor;
        restyled = true;
    }

    let (width, height, before) = if restyled {
        (width, height, 1.0)
    } else {
        (intrinsic.width, intrinsic.height, intrinsic.acquired_scale)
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
