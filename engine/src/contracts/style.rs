use super::{Error, FontSize, Length, PageSide};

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
pub(crate) enum ListStyleType {
    #[default]
    Disc,
    Circle,
    Square,
    Decimal,
    LowerAlpha,
    UpperAlpha,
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

    pub(crate) min_width: Width,

    pub(crate) max_width: Width,
    pub(crate) table: TableStyle,
    pub display: Display,

    pub(crate) flex_container: FlexContainerStyle,

    pub(crate) flex_item: FlexItemStyle,
    pub text_align: TextAlign,
    pub font_family: FontFamily,

    pub(crate) font_families: std::sync::Arc<[String]>,
    pub font_weight: FontWeight,
    pub font_style: FontStyle,

    pub border: BorderEdges,

    pub surface: Surface,

    pub paints: bool,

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

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Surface {
    #[default]
    Canvas,
    Colour(Rgb),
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
pub(crate) enum FlexDirection {
    #[default]
    Row,
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FlexJustify {
    #[default]
    Start,
    End,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FlexAlign {
    #[default]
    Stretch,
    Start,
    End,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum FlexBasis {
    #[default]
    Auto,
    Content,
    Fixed(Spacing),
    Percent(f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FlexFactor(f32);

impl FlexFactor {
    pub(crate) const ZERO: Self = Self(0.0);
    pub(crate) const ONE: Self = Self(1.0);

    pub(crate) fn new(value: f32) -> Option<Self> {
        (value.is_finite() && value >= 0.0).then_some(Self(value))
    }

    pub(crate) fn get(self) -> f32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FlexContainerStyle {
    pub(crate) direction: FlexDirection,
    pub(crate) justify: FlexJustify,
    pub(crate) align_items: FlexAlign,
    pub(crate) row_gap: Spacing,
}

impl Default for FlexContainerStyle {
    fn default() -> Self {
        Self {
            direction: FlexDirection::Row,
            justify: FlexJustify::Start,
            align_items: FlexAlign::Stretch,
            row_gap: Spacing::points(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FlexItemStyle {
    pub(crate) grow: FlexFactor,
    pub(crate) shrink: FlexFactor,
    pub(crate) basis: FlexBasis,
    pub(crate) align_self: Option<FlexAlign>,
}

impl Default for FlexItemStyle {
    fn default() -> Self {
        Self {
            grow: FlexFactor::ZERO,
            shrink: FlexFactor::ONE,
            basis: FlexBasis::Auto,
            align_self: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontFamily {
    #[default]
    Times,
    Helvetica,
    Courier,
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
pub(crate) enum BorderModel {
    #[default]
    Separate,
    Collapse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum CellAlign {
    Top,
    #[default]
    Middle,
    Bottom,
    Baseline,
}

impl CellAlign {
    #[must_use]
    pub(crate) fn offset(self, free: f32) -> Option<f32> {
        match self {
            Self::Top => Some(0.0),
            Self::Middle => Some(free.max(0.0) / 2.0),
            Self::Bottom => Some(free.max(0.0)),
            Self::Baseline => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TableStyle {
    pub(crate) borders: BorderModel,
    pub(crate) spacing_across: Spacing,
    pub(crate) spacing_down: Spacing,
    pub(crate) cell_align: CellAlign,
}

pub(crate) const DEFAULT_CELL_SPACING: f32 = 1.5;

impl Default for TableStyle {
    fn default() -> Self {
        Self {
            borders: BorderModel::Separate,
            spacing_across: Spacing::points(DEFAULT_CELL_SPACING),
            spacing_down: Spacing::points(DEFAULT_CELL_SPACING),
            cell_align: CellAlign::Middle,
        }
    }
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
}

impl Spacing {
    pub const ZERO: Self = Self {
        points: 0.0,
        em: 0.0,
    };

    #[must_use]
    pub const fn points(value: f32) -> Self {
        Self {
            points: value,
            em: 0.0,
        }
    }

    #[must_use]
    pub const fn em(value: f32) -> Self {
        Self {
            points: 0.0,
            em: value,
        }
    }

    #[must_use]
    pub(crate) fn is_negative(self) -> bool {
        self.points < 0.0 || self.em < 0.0
    }

    pub fn resolve(self, font_size: FontSize) -> Result<Length, Error> {
        Length::try_new(
            self.em.mul_add(font_size.get(), self.points),
            "resolving a relative length",
        )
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
        let finite = spacing.points.is_finite() && spacing.em.is_finite();
        (finite && !spacing.is_negative()).then_some(Self(GapRepr::Length(spacing)))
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ColumnSpan(usize);

impl ColumnSpan {
    pub(crate) const MAX: usize = 1000;

    pub(crate) const ONE: Self = Self(1);

    #[must_use]
    pub(crate) const fn clamped(count: usize) -> Self {
        if count < 1 {
            Self(1)
        } else if count > Self::MAX {
            Self(Self::MAX)
        } else {
            Self(count)
        }
    }

    #[must_use]
    pub(crate) const fn get(self) -> usize {
        self.0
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
