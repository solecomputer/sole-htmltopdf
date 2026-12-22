#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SvgVerdict {
    Drawable,

    Refused(SvgRefusal),
}

#[derive(Debug)]
pub(crate) struct Drawn {
    pub(crate) graphic: crate::contracts::VectorGraphic,

    pub(crate) unmet: Vec<UnmetPresentation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnmetPresentation {
    DashedStrokeDrawnSolid,

    UrlPaintNotPainted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SvgRefusal {
    ForeignNamespace,

    UnsupportedElement,

    UnsupportedAttribute,

    UnsupportedValue,

    Text,
}
