use super::border;
use super::border::SpecifiedColour;
use crate::contracts::{DecorationStyle, FontStyle, TextAlign};

pub(crate) const USER_AGENT_STYLESHEET: &str = include_str!("../../data/ua.css");

pub(crate) const MODERN_DEFAULT_STYLESHEET: &str = include_str!("../../data/ua_modern.css");

pub(crate) const MAX_LENGTH_POINTS: f32 = 1_000_000.0;

pub(crate) const NORMAL_LINE_HEIGHT: f32 = 1.2;

pub(super) const SAMPLE_LIMIT: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Property {
    FontSize(crate::contracts::Spacing),

    Margin(crate::contracts::MarginEdges),

    Padding(crate::contracts::SpacingEdges),

    MarginSide(crate::contracts::PageEdge, crate::contracts::MarginValue),

    PaddingSide(crate::contracts::PageEdge, crate::contracts::Spacing),
    LineHeight(crate::contracts::Spacing),

    ColumnCount(Option<u32>),

    ColumnWidth(Option<crate::contracts::Spacing>),

    Columns(Option<u32>, Option<crate::contracts::Spacing>),
    Width(crate::contracts::Width),
    Height(crate::contracts::Width),
    BoxSizing(crate::contracts::BoxSizing),
    DisplayNone,

    DisplayListItem,

    ListStyle(crate::contracts::ListStyleType),

    ListStyleShorthand(
        crate::contracts::ListStyleType,
        crate::contracts::ListPosition,
        crate::contracts::ListImage,
    ),

    ListStylePosition(crate::contracts::ListPosition),

    ListStyleImage(crate::contracts::ListImage),
    TextLines(crate::contracts::DecorationLines),
    VerticalAlign(crate::contracts::VerticalAlign),
    WhiteSpace(crate::contracts::WhiteSpace),
    MinWidth(crate::contracts::Width),
    MaxWidth(crate::contracts::Width),
    Display(crate::contracts::Display),
    FlexContainer(FlexContainerUpdate),
    FlexItem(FlexItemUpdate),
    TextAlign(TextAlign),
    FontFamily {
        names: std::sync::Arc<[String]>,
        fallback: crate::contracts::FontFamily,
    },

    FontFamilyOfParent,
    FontWeight(crate::contracts::FontWeight),
    FontStyle(FontStyle),

    Background(BackgroundValue),

    Color(SpecifiedColour),

    Border(border::Update),
    BorderCollapse(crate::contracts::BorderModel),

    BorderSpacing(crate::contracts::Spacing, crate::contracts::Spacing),
    BreakBefore(crate::contracts::PageBreak),
    BreakAfter(crate::contracts::PageBreak),
    BreakInside(crate::contracts::BreakInside),
    Orphans(std::num::NonZeroUsize),
    Widows(std::num::NonZeroUsize),

    TextDecoration(DecorationValue),

    TextDecorationColour(SpecifiedColour),

    TextDecorationThickness(DecorationThickness),
    TextDecorationStyle(DecorationStyle),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum DecorationThickness {
    Auto,
    Length(crate::contracts::Spacing),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DecorationValue {
    pub(crate) lines: crate::contracts::DecorationLines,
    pub(crate) colour: Option<SpecifiedColour>,
    pub(crate) thickness: Option<DecorationThickness>,

    pub(crate) style: DecorationStyle,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FlexContainerUpdate {
    Nowrap,
    Direction(crate::contracts::FlexDirection),
    Justify(crate::contracts::FlexJustify),
    AlignItems(crate::contracts::FlexAlign),
    RowGap(crate::contracts::Spacing),

    ColumnGap(DeclaredGap),

    Gap(crate::contracts::Spacing, DeclaredGap),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum DeclaredGap {
    Normal,
    Length(crate::contracts::Spacing),

    Percent(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FlexItemUpdate {
    Grow(crate::contracts::FlexFactor),
    Shrink(crate::contracts::FlexFactor),
    Basis(crate::contracts::FlexBasis),
    AlignSelf(Option<crate::contracts::FlexAlign>),
    Flex {
        grow: crate::contracts::FlexFactor,
        shrink: crate::contracts::FlexFactor,
        basis: crate::contracts::FlexBasis,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Declared {
    pub(crate) property: Property,
    pub(crate) important: bool,
}

pub(super) const COLOR_NAMING: border::Naming = border::Naming {
    value: "color",
    keyword: "color",
};

pub(super) const BACKGROUND_NAMING: border::Naming = border::Naming {
    value: "background-color",
    keyword: "background-color",
};

pub(super) const DECORATION_NAMING: border::Naming = border::Naming {
    value: "text-decoration colour",
    keyword: "text-decoration",
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BackgroundValue {
    Transparent,
    Colour(SpecifiedColour),

    Unhonourable(String),
}

#[derive(Debug, Default)]
pub(crate) struct Parsed {
    pub(crate) declarations: Vec<Declared>,

    pub(crate) names: Vec<String>,

    pub(crate) unsupported: Sampled,

    pub(crate) malformed: Sampled,

    pub(crate) translated: Sampled,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Sampled {
    pub(crate) samples: Vec<String>,
    pub(crate) total: usize,
}

impl Sampled {
    pub(crate) fn record(&mut self, what: &str) {
        self.record_counted(what, 1);
    }

    pub(crate) fn record_counted(&mut self, what: &str, count: usize) {
        self.total = self.total.saturating_add(count);
        if self.samples.len() < SAMPLE_LIMIT && !self.samples.iter().any(|s| s == what) {
            self.samples.push(what.to_owned());
        }
    }

    pub(crate) fn merge(&mut self, other: &Self) {
        self.total = self.total.saturating_add(other.total);
        for sample in &other.samples {
            if self.samples.len() < SAMPLE_LIMIT && !self.samples.contains(sample) {
                self.samples.push(sample.clone());
            }
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.total == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    UserAgent,

    User,

    Author,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SheetSyntax {
    RetainedTypeOnly,
    OriginalTypeOnly,
    OriginalResolution,
}

#[derive(Debug)]
enum SheetPolicy {
    RetainedUserAgent,
    RetainedAuthor,
    OriginalUser,
    ModernUserAgent,
    ModernAuthor,
    ModernUser,
}

#[derive(Debug)]
pub(crate) struct StylesheetContext {
    environment: crate::contracts::MediaEnvironment,
    policy: SheetPolicy,
    base: Option<std::path::PathBuf>,

    box_widths: crate::contracts::BoxWidthRules,
}

impl StylesheetContext {
    #[must_use]
    pub(crate) const fn new(
        origin: Origin,
        environment: crate::contracts::MediaEnvironment,
        box_widths: crate::contracts::BoxWidthRules,
    ) -> Self {
        use crate::contracts::MediaResolution;
        let policy = match (origin, environment.resolution) {
            (Origin::UserAgent, MediaResolution::Unsupported) => SheetPolicy::RetainedUserAgent,
            (Origin::Author, MediaResolution::Unsupported) => SheetPolicy::RetainedAuthor,
            (Origin::User, MediaResolution::Unsupported) => SheetPolicy::OriginalUser,
            (
                Origin::UserAgent,
                MediaResolution::NativeInfinite | MediaResolution::Device { .. },
            ) => SheetPolicy::ModernUserAgent,
            (Origin::Author, MediaResolution::NativeInfinite | MediaResolution::Device { .. }) => {
                SheetPolicy::ModernAuthor
            }
            (Origin::User, MediaResolution::NativeInfinite | MediaResolution::Device { .. }) => {
                SheetPolicy::ModernUser
            }
        };
        Self {
            environment,
            policy,
            base: None,
            box_widths,
        }
    }

    #[must_use]
    pub(crate) const fn box_widths(&self) -> crate::contracts::BoxWidthRules {
        self.box_widths
    }

    #[must_use]
    pub(crate) fn with_base(mut self, base: Option<std::path::PathBuf>) -> Self {
        self.base = base;
        self
    }

    #[must_use]
    pub(crate) fn base(&self) -> Option<&std::path::Path> {
        self.base.as_deref()
    }

    #[must_use]
    pub(crate) const fn environment(&self) -> crate::contracts::MediaEnvironment {
        self.environment
    }

    #[must_use]
    pub(crate) const fn origin(&self) -> Origin {
        match self.policy {
            SheetPolicy::RetainedUserAgent | SheetPolicy::ModernUserAgent => Origin::UserAgent,
            SheetPolicy::RetainedAuthor | SheetPolicy::ModernAuthor => Origin::Author,
            SheetPolicy::OriginalUser | SheetPolicy::ModernUser => Origin::User,
        }
    }

    #[must_use]
    pub(crate) const fn syntax(&self) -> SheetSyntax {
        match self.policy {
            SheetPolicy::RetainedUserAgent | SheetPolicy::RetainedAuthor => {
                SheetSyntax::RetainedTypeOnly
            }
            SheetPolicy::OriginalUser => SheetSyntax::OriginalTypeOnly,
            SheetPolicy::ModernUserAgent | SheetPolicy::ModernAuthor | SheetPolicy::ModernUser => {
                SheetSyntax::OriginalResolution
            }
        }
    }
}

pub(crate) struct Rule {
    pub(crate) origin: Origin,
    pub(crate) selectors: crate::selector::SelectorList,
    pub(crate) declarations: Vec<Declared>,

    pub(crate) names: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Sheet {
    pub(crate) rules: Vec<Rule>,
    pub(crate) font_faces: Vec<super::font_face::FaceRule>,

    pub(crate) user_at_rules: Sampled,
    pub(crate) unsupported: Sampled,
    pub(crate) malformed: Sampled,

    pub(crate) unterminated: bool,

    pub(crate) refused_selectors: Sampled,

    pub(crate) page_selectors: Sampled,

    pub(crate) page: super::page::PageRules,

    pub(crate) contexts: Vec<crate::contracts::ContextRule>,

    pub(crate) media_unsupported: Sampled,

    pub(crate) media_malformed: Sampled,

    pub(crate) media_too_deep: usize,

    pub(crate) translated: Sampled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MediaValue {
    Known(bool),
    Unsupported,
    Malformed,
}
