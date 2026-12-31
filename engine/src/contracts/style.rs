use super::{
    ColumnSpan, Error, FlexContainerStyle, FlexItemStyle, FontSize, Length, PageSide, TableStyle,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb {
    red: f32,
    green: f32,
    blue: f32,
}

impl Rgb {
    pub const BLACK: Self = Self {
        red: 0.0,
        green: 0.0,
        blue: 0.0,
    };

    pub const WHITE: Self = Self {
        red: 1.0,
        green: 1.0,
        blue: 1.0,
    };

    pub fn try_new(red: f32, green: f32, blue: f32) -> Result<Self, Error> {
        for channel in [red, green, blue] {
            if !channel.is_finite() || !(0.0..=1.0).contains(&channel) {
                return Err(Error::ColourOutOfRange { channel });
            }
        }
        Ok(Self { red, green, blue })
    }

    #[must_use]
    pub fn from_bytes(red: u8, green: u8, blue: u8) -> Self {
        let scale = |channel: u8| f32::from(channel) / 255.0;
        Self {
            red: scale(red),
            green: scale(green),
            blue: scale(blue),
        }
    }

    #[must_use]
    pub const fn channels(self) -> (f32, f32, f32) {
        (self.red, self.green, self.blue)
    }

    #[must_use]
    pub fn is_black(self) -> bool {
        self == Self::BLACK
    }

    #[must_use]
    pub fn contrast_with(self, other: Self) -> f32 {
        let (high, low) = {
            let (a, b) = (self.luminance(), other.luminance());
            if a >= b { (a, b) } else { (b, a) }
        };
        (high + 0.05) / (low + 0.05)
    }

    fn luminance(self) -> f32 {
        let linear = |channel: f32| {
            if channel <= 0.039_28 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }

    #[must_use]
    pub fn over(self, alpha: f32, surface: Surface) -> Self {
        let alpha = if alpha.is_finite() {
            alpha.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let (behind_red, behind_green, behind_blue) = match surface {
            Surface::Canvas => Rgb::WHITE.channels(),
            Surface::Colour(colour) => colour.channels(),
            Surface::Radial(image) => image.end.channels(),
        };
        let mix =
            |front: f32, behind: f32| (front * alpha + behind * (1.0 - alpha)).clamp(0.0, 1.0);
        Self {
            red: mix(self.red, behind_red),
            green: mix(self.green, behind_green),
            blue: mix(self.blue, behind_blue),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum BorderSide {
    #[default]
    None,
    Solid {
        width: Length,
        colour: Rgb,
    },
}

impl BorderSide {
    #[must_use]
    pub fn solid(width: Length, colour: Rgb) -> Self {
        if width.get() > 0.0 {
            Self::Solid { width, colour }
        } else {
            Self::None
        }
    }

    #[must_use]
    pub fn used_width(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Solid { width, .. } => width.get(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BorderEdges {
    pub top: BorderSide,
    pub right: BorderSide,
    pub bottom: BorderSide,
    pub left: BorderSide,
}

impl BorderEdges {
    #[must_use]
    pub fn horizontal(self) -> f32 {
        self.left.used_width() + self.right.used_width()
    }

    #[must_use]
    pub fn vertical(self) -> f32 {
        self.top.used_width() + self.bottom.used_width()
    }

    #[must_use]
    pub fn any(self) -> bool {
        self.top != BorderSide::None
            || self.right != BorderSide::None
            || self.bottom != BorderSide::None
            || self.left != BorderSide::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WhiteSpace {
    #[default]
    Normal,
    Nowrap,
    Pre,
    PreWrap,
    PreLine,
}

impl WhiteSpace {
    #[must_use]
    pub(crate) fn keeps_newlines(self) -> bool {
        match self {
            Self::Pre | Self::PreWrap | Self::PreLine => true,
            Self::Normal | Self::Nowrap => false,
        }
    }

    #[must_use]
    pub(crate) fn keeps_spaces(self) -> bool {
        match self {
            Self::Pre | Self::PreWrap => true,
            Self::Normal | Self::Nowrap | Self::PreLine => false,
        }
    }

    #[must_use]
    pub(crate) fn wraps(self) -> bool {
        match self {
            Self::Normal | Self::PreWrap | Self::PreLine => true,
            Self::Nowrap | Self::Pre => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WordWrap {
    #[default]
    Normal,

    BreakWord,

    OrdinaryOnly,

    Anywhere,

    BreakAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum OverflowWrap {
    #[default]
    Normal,
    BreakWord,
    OrdinaryOnly,
    Anywhere,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WordBreak {
    #[default]
    Normal,
    BreakAll,
    OrdinaryOnly,
    Anywhere,
}

impl WordWrap {
    #[must_use]
    pub(crate) const fn breaks_all(self) -> bool {
        match self {
            Self::BreakAll => true,
            Self::Normal | Self::Anywhere | Self::BreakWord | Self::OrdinaryOnly => false,
        }
    }

    #[must_use]
    pub(crate) fn of(overflow: OverflowWrap, word: WordBreak) -> Self {
        match word {
            WordBreak::BreakAll => Self::BreakAll,
            WordBreak::Anywhere => Self::Anywhere,
            WordBreak::OrdinaryOnly => Self::OrdinaryOnly,
            WordBreak::Normal => match overflow {
                OverflowWrap::Normal => Self::Normal,
                OverflowWrap::OrdinaryOnly => Self::OrdinaryOnly,
                OverflowWrap::BreakWord => Self::BreakWord,
                OverflowWrap::Anywhere => Self::Anywhere,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TextTransform {
    #[default]
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

impl TextTransform {
    #[must_use]
    pub(crate) fn apply(self, text: &str) -> String {
        use unicode_segmentation::UnicodeSegmentation;
        match self {
            Self::None => text.to_owned(),
            Self::Uppercase => text.to_uppercase(),
            Self::Lowercase => text.to_lowercase(),
            Self::Capitalize => {
                let mut out = String::with_capacity(text.len());
                for word in text.split_word_bounds() {
                    let mut characters = word.chars();
                    match characters.next() {
                        Some(first) if first.is_alphanumeric() => {
                            out.extend(first.to_uppercase());
                            out.push_str(characters.as_str());
                        }
                        Some(_) | None => out.push_str(word),
                    }
                }
                out
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ListStyleType {
    #[default]
    Disc,
    Circle,
    Square,
    Decimal,
    DecimalLeadingZero,
    LowerAlpha,
    UpperAlpha,
    LowerGreek,
    LowerRoman,
    UpperRoman,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ListPosition {
    #[default]
    Outside,

    Inside,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum ListImage {
    #[default]
    None,

    Url {
        href: String,
        base: Option<std::path::PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ListStyle {
    pub(crate) marker: ListStyleType,

    pub(crate) image: ListImage,

    pub(crate) position: ListPosition,

    pub(crate) item: bool,

    pub(crate) start: Option<i32>,

    pub(crate) value: Option<i32>,

    pub(crate) reversed: bool,
}

pub(crate) const MAX_COLUMN_COUNT: u32 = 100;

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ComputedStyle {
    pub font_size: FontSize,
    pub margin: SpacingEdges,

    pub(crate) auto_margins: AutoMargins,
    pub padding: SpacingEdges,

    pub line_height: Spacing,

    pub text_indent: Spacing,

    pub(crate) letter_spacing: Spacing,
    pub(crate) word_spacing: Spacing,

    pub(crate) column_rule: Option<super::ColumnRule>,

    pub(crate) rule_parts: Option<super::RuleParts>,

    pub(crate) outline: Option<super::BoxOutline>,

    pub column_count: Option<u32>,

    pub column_width: Option<Spacing>,

    pub column_gap: ColumnGap,
    pub width: Width,
    pub(crate) box_sizing: BoxSizing,

    pub(crate) height: Width,
    pub(crate) page_breaks: PageBreaks,
    pub(crate) list: ListStyle,
    pub(crate) marks: super::TextMarks,
    pub(crate) white_space: WhiteSpace,

    pub(crate) tab_size: super::TabSize,

    pub(crate) underline_offset: Option<Spacing>,

    pub(crate) custom: Option<std::sync::Arc<super::Env>>,

    pub(crate) caps: super::FontCaps,

    pub(crate) quotes: super::Quotes,
    pub(crate) counters: super::CounterOps,

    pub(crate) box_shadows: Vec<super::BoxShadowSpec>,

    pub(crate) shadows: Vec<super::UsedShadow>,

    pub(crate) overflow_wrap: OverflowWrap,

    pub(crate) word_break: WordBreak,

    pub(crate) text_transform: TextTransform,

    pub(crate) visibility: super::Visibility,

    pub(crate) opacity: super::Opacity,

    pub(crate) fade: super::Fade,

    pub(crate) drawn_surface: Surface,

    pub(crate) min_width: Width,

    pub(crate) min_height: Width,
    pub(crate) max_height: Width,
    pub(crate) object_fit: crate::contracts::ObjectFit,
    pub(crate) object_position: crate::contracts::ObjectPosition,

    pub(crate) aspect_ratio: Option<AspectRatio>,

    pub(crate) text_shadow: Option<super::TextShadowSpec>,

    pub(crate) border_radius: super::RadiusSpec,

    pub(crate) max_width: Width,
    pub(crate) table: TableStyle,
    pub display: Display,

    pub(crate) flex_container: FlexContainerStyle,

    pub(crate) flex_item: FlexItemStyle,
    pub text_align: TextAlign,
    pub text_align_last: Option<TextAlign>,
    pub font_family: FontFamily,

    pub(crate) font_families: std::sync::Arc<[String]>,
    pub font_weight: FontWeight,
    pub font_style: FontStyle,

    pub border: BorderEdges,

    pub surface: Surface,

    pub(crate) surface_declared: bool,

    pub paints: bool,

    pub(crate) backdrop_lost: bool,

    pub colour: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PageBreak {
    #[default]
    Auto,

    Avoid,
    Page,

    Sided(PageSide),
}

impl PageBreak {
    #[must_use]
    pub(crate) fn forces(self) -> bool {
        match self {
            Self::Page | Self::Sided(_) => true,
            Self::Auto | Self::Avoid => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct PageBreaks {
    pub(crate) before: PageBreak,
    pub(crate) after: PageBreak,
    pub(crate) inside: BreakInside,

    pub(crate) lines: LineLimits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LineLimits {
    pub(crate) orphans: std::num::NonZeroUsize,
    pub(crate) widows: std::num::NonZeroUsize,
}

impl Default for LineLimits {
    fn default() -> Self {
        Self {
            orphans: std::num::NonZeroUsize::MIN,
            widows: std::num::NonZeroUsize::MIN,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BreakInside {
    #[default]
    Auto,
    Avoid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BoxSizing {
    #[default]
    ContentBox,
    BorderBox,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Radial {
    pub(crate) shape: RadialShape,
    pub(crate) start: Rgb,
    pub(crate) end: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RadialShape {
    Circle,
    Ellipse,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Surface {
    #[default]
    Canvas,
    Colour(Rgb),
    Radial(Radial),
}

impl Surface {
    #[must_use]
    pub(crate) fn colour_or_canvas(self) -> Rgb {
        match self {
            Self::Canvas => Rgb::WHITE,
            Self::Colour(colour) => colour,
            Self::Radial(image) => image.end,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BorderStyle {
    #[default]
    None,
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    Block,
    #[default]
    Inline,

    Flex,

    InlineFlex,

    InlineBlock,

    Table,

    RowGroup,
    Row,
    Cell,

    ColumnGroup,

    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontFamily {
    #[default]
    Times,
    Helvetica,
    Courier,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum FallbackStyle {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

impl From<crate::metrics::Face> for FallbackStyle {
    fn from(face: crate::metrics::Face) -> Self {
        use crate::metrics::Face;
        match face {
            Face::TimesRoman | Face::Helvetica | Face::Courier => Self::Regular,
            Face::TimesBold | Face::HelveticaBold | Face::CourierBold => Self::Bold,
            Face::TimesItalic | Face::HelveticaOblique | Face::CourierOblique => Self::Italic,
            Face::TimesBoldItalic | Face::HelveticaBoldOblique | Face::CourierBoldOblique => {
                Self::BoldItalic
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontWeight {
    #[default]
    Normal,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Right,
    Center,
    Justify,
}

impl ComputedStyle {
    #[must_use]
    pub(crate) const fn outer_display(&self) -> Display {
        match (self.display, self.flex_container.wrap) {
            (Display::Flex, super::FlexWrap::Grid(_)) => Display::Block,
            (display, _) => display,
        }
    }

    pub(crate) const fn set_margin_side(
        &mut self,
        edge: crate::contracts::PageEdge,
        value: MarginValue,
    ) {
        match value {
            MarginValue::Length(length) => {
                self.margin.set(edge, length);
                self.auto_margins.set(edge, false);
            }
            MarginValue::Auto => self.auto_margins.set(edge, true),
        }
    }

    pub(crate) const fn set_margin_edges(&mut self, edges: MarginEdges) {
        self.set_margin_side(crate::contracts::PageEdge::Top, edges.top);
        self.set_margin_side(crate::contracts::PageEdge::Right, edges.right);
        self.set_margin_side(crate::contracts::PageEdge::Bottom, edges.bottom);
        self.set_margin_side(crate::contracts::PageEdge::Left, edges.left);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum MarginValue {
    Length(Spacing),
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MarginEdges {
    pub(crate) top: MarginValue,
    pub(crate) right: MarginValue,
    pub(crate) bottom: MarginValue,
    pub(crate) left: MarginValue,
}

impl MarginEdges {
    #[must_use]
    pub(crate) const fn from_lengths(edges: SpacingEdges) -> Self {
        Self {
            top: MarginValue::Length(edges.top),
            right: MarginValue::Length(edges.right),
            bottom: MarginValue::Length(edges.bottom),
            left: MarginValue::Length(edges.left),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct AutoMargins {
    sides: u8,
}

impl AutoMargins {
    #[must_use]
    pub(crate) const fn get(self, edge: crate::contracts::PageEdge) -> bool {
        self.sides & Self::bit(edge) != 0
    }

    pub(crate) const fn set(&mut self, edge: crate::contracts::PageEdge, value: bool) {
        if value {
            self.sides |= Self::bit(edge);
        } else {
            self.sides &= !Self::bit(edge);
        }
    }

    const fn bit(edge: crate::contracts::PageEdge) -> u8 {
        match edge {
            crate::contracts::PageEdge::Top => 1,
            crate::contracts::PageEdge::Right => 2,
            crate::contracts::PageEdge::Bottom => 4,
            crate::contracts::PageEdge::Left => 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Edges {
    pub top: Length,
    pub right: Length,
    pub bottom: Length,
    pub left: Length,
}

impl Edges {
    #[must_use]
    pub const fn uniform(value: Length) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    #[must_use]
    pub const fn new(top: Length, right: Length, bottom: Length, left: Length) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    #[must_use]
    pub const fn zero() -> Self {
        Self::uniform(Length::ZERO)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spacing {
    pub points: f32,
    pub em: f32,

    pub(crate) rem: f32,
}

impl Spacing {
    pub const ZERO: Self = Self {
        points: 0.0,
        em: 0.0,
        rem: 0.0,
    };

    #[must_use]
    pub const fn points(value: f32) -> Self {
        Self {
            points: value,
            em: 0.0,
            rem: 0.0,
        }
    }

    #[must_use]
    pub const fn em(value: f32) -> Self {
        Self {
            points: 0.0,
            em: value,
            rem: 0.0,
        }
    }

    #[must_use]
    pub const fn rem(value: f32) -> Self {
        Self {
            points: 0.0,
            em: 0.0,
            rem: value,
        }
    }

    #[must_use]
    pub(crate) fn is_absolute(self) -> bool {
        self.em == 0.0 && self.rem == 0.0
    }

    #[must_use]
    pub(crate) fn is_finite(self) -> bool {
        self.points.is_finite() && self.em.is_finite() && self.rem.is_finite()
    }

    #[must_use]
    pub(crate) fn is_zero(self) -> bool {
        self.points == 0.0 && self.em == 0.0 && self.rem == 0.0
    }

    #[must_use]
    pub(crate) fn is_negative(self) -> bool {
        self.points < 0.0 || self.em < 0.0 || self.rem < 0.0
    }

    #[must_use]
    pub(crate) fn combined(self, other: Self, sign: f32) -> Self {
        Self {
            points: self.points + sign * other.points,
            em: self.em + sign * other.em,
            rem: self.rem + sign * other.rem,
        }
    }

    #[must_use]
    pub(crate) fn scaled(self, factor: f32) -> Self {
        Self {
            points: self.points * factor,
            em: self.em * factor,
            rem: self.rem * factor,
        }
    }

    #[must_use]
    pub(crate) fn within(self, limit: f32) -> bool {
        [self.points, self.em, self.rem]
            .iter()
            .all(|part| part.is_finite() && part.abs() <= limit)
    }

    pub fn resolve(self, font_size: FontSize) -> Result<Length, Error> {
        Length::try_new(
            self.rem.mul_add(
                font_size.root(),
                self.em.mul_add(font_size.get(), self.points),
            ),
            "resolving a relative length",
        )
    }
}

const MOST_HEIGHT_POINTS: f32 = 1.0e6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AspectRatio(f32);

impl AspectRatio {
    #[must_use]
    pub(crate) fn try_new(width: f32, height: f32) -> Option<Self> {
        let ratio = width / height;
        (width.is_finite()
            && height.is_finite()
            && width > 0.0
            && height > 0.0
            && ratio.is_finite()
            && ratio > 0.0)
            .then_some(Self(ratio))
    }

    #[must_use]
    pub(crate) fn height_of(self, width: Spacing) -> Option<Spacing> {
        let height = width.scaled(1.0 / self.0);
        height.within(MOST_HEIGHT_POINTS).then_some(height)
    }
}

const MAX_PERCENT_COLUMN_GAP: f32 = 1_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GapFraction(f32);

impl GapFraction {
    #[must_use]
    pub(crate) fn try_new(fraction: f32) -> Option<Self> {
        (fraction.is_finite() && (0.0..=MAX_PERCENT_COLUMN_GAP / 100.0).contains(&fraction))
            .then_some(Self(fraction))
    }

    #[must_use]
    pub(crate) const fn get(self) -> f32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnGap(GapRepr);

#[derive(Debug, Clone, Copy, PartialEq)]
enum GapRepr {
    Normal,
    Length(Spacing),
    Percent(GapFraction),
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum GapValue {
    Normal,
    Length(Spacing),

    Percent(f32),
}

impl ColumnGap {
    #[must_use]
    pub const fn normal() -> Self {
        Self(GapRepr::Normal)
    }

    #[must_use]
    pub fn try_length(spacing: Spacing) -> Option<Self> {
        (spacing.is_finite() && !spacing.is_negative()).then_some(Self(GapRepr::Length(spacing)))
    }

    #[must_use]
    pub fn try_fraction(fraction: f32) -> Option<Self> {
        GapFraction::try_new(fraction).map(|fraction| Self(GapRepr::Percent(fraction)))
    }

    #[must_use]
    pub const fn value(self) -> GapValue {
        match self.0 {
            GapRepr::Normal => GapValue::Normal,
            GapRepr::Length(spacing) => GapValue::Length(spacing),
            GapRepr::Percent(fraction) => GapValue::Percent(fraction.get()),
        }
    }

    #[must_use]
    pub(crate) fn fraction(self) -> Option<GapFraction> {
        match self.0 {
            GapRepr::Percent(fraction) => Some(fraction),
            GapRepr::Normal | GapRepr::Length(_) => None,
        }
    }

    #[must_use]
    pub(crate) fn length(self) -> Option<Spacing> {
        match self.0 {
            GapRepr::Length(spacing) => Some(spacing),
            GapRepr::Normal | GapRepr::Percent(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Width {
    #[default]
    Auto,

    Fixed(Spacing),

    Percent(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct SpacingEdges {
    pub top: Spacing,
    pub right: Spacing,
    pub bottom: Spacing,
    pub left: Spacing,
}

impl SpacingEdges {
    #[must_use]
    pub const fn uniform(value: Spacing) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    pub(crate) const fn set(&mut self, edge: crate::contracts::PageEdge, value: Spacing) {
        match edge {
            crate::contracts::PageEdge::Top => self.top = value,
            crate::contracts::PageEdge::Right => self.right = value,
            crate::contracts::PageEdge::Bottom => self.bottom = value,
            crate::contracts::PageEdge::Left => self.left = value,
        }
    }

    pub fn resolve(self, font_size: FontSize) -> Result<Edges, Error> {
        Ok(Edges {
            top: self.top.resolve(font_size)?,
            right: self.right.resolve(font_size)?,
            bottom: self.bottom.resolve(font_size)?,
            left: self.left.resolve(font_size)?,
        })
    }
}

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct StyledNode {
    pub tag: Option<String>,

    pub text: Option<String>,
    pub style: ComputedStyle,

    pub image: Option<ImageRequest>,

    pub(crate) graphic: Option<std::sync::Arc<crate::contracts::VectorGraphic>>,

    pub(crate) link: Option<super::LinkTarget>,

    pub(crate) anchor: Option<crate::fragments::AnchorId>,

    pub(crate) span: ColumnSpan,

    pub(crate) contents: bool,
    pub children: Vec<StyledNode>,
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ImageRequest {
    pub source: String,

    pub alt: Option<String>,

    pub width: Option<f32>,
    pub height: Option<f32>,
}

#[derive(Debug, PartialEq)]
#[non_exhaustive]
pub struct StyledTree {
    pub(crate) author_page: super::AuthorPage,
    pub(crate) font_faces: Vec<crate::font::FaceRequest>,

    pub(crate) furniture: super::PageFurniture,

    pub(crate) fragments: crate::fragments::FragmentSources,
    pub root: StyledNode,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[non_exhaustive]
pub(crate) struct RootSeed {
    pub font_size: Option<FontSize>,
    pub font_family: Option<FontFamily>,
    pub colour: Option<Rgb>,
}
