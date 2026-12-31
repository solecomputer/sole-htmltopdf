use super::{ComputedStyle, FlexContainerUpdate, FlexItemUpdate, Property, Sampled, css};

pub(super) fn choose_size(
    properties: &mut Vec<Property>,
    style: &mut ComputedStyle,
    parent: &ComputedStyle,
    root: bool,
    diagnostics: &mut super::Diagnostics,
) {
    let mut chosen = false;
    properties.reverse();
    properties.retain(|property| {
        let size = if let Property::FontSize(value) = property {
            *value
        } else if let Property::Font(parts) = property {
            parts.size
        } else if let Property::Math(math) = property {
            let Some(size) = math.font_size(parent.font_size) else {
                return true;
            };
            size
        } else {
            return true;
        };
        let Ok(candidate) = size
            .resolve(parent.font_size)
            .and_then(|length| parent.font_size.with_size(length.get()))
        else {
            diagnostics.out_of_range.record("font-size");
            return true;
        };
        if !chosen {
            if let Property::Math(math) = property
                && math.name() == "font"
            {
                let basis = if root {
                    candidate.rooted_here()
                } else {
                    candidate
                };
                if !matches!(
                    math.settle(parent.font_size, basis),
                    css::Outcome::Value(_) | css::Outcome::Translated { .. }
                ) {
                    diagnostics.malformed.record("font");
                    return false;
                }
            }
            style.font_size = candidate;
            chosen = true;
        }
        true
    });
    properties.reverse();
}

#[must_use]
pub(super) fn settle(
    property: Property,
    parent: crate::contracts::FontSize,
    element: crate::contracts::FontSize,
    diagnostics: &mut super::Diagnostics,
) -> Option<Property> {
    let Property::Math(math) = property else {
        return Some(property);
    };
    match math.settle(parent, element) {
        css::Outcome::Value(value) => Some(value),
        css::Outcome::Translated { property, what } => {
            diagnostics.translated.record(&what);
            Some(property)
        }
        css::Outcome::Refused(what) => {
            diagnostics.unsupported.record(&what);
            None
        }
        css::Outcome::Malformed | css::Outcome::Unknown => {
            diagnostics.malformed.record(math.name());
            None
        }
    }
}

#[must_use]
fn grid_tracks(
    tracks: crate::contracts::GridTracks<css::DeclaredTrackMinimum>,
    font: crate::contracts::FontSize,
) -> Option<crate::contracts::GridTracks> {
    use crate::contracts::GridTracks;
    Some(match tracks {
        GridTracks::Fixed(count) => GridTracks::Fixed(count),
        GridTracks::Fit(value) => GridTracks::Fit(value.resolve(font)?),
        GridTracks::Fill(value) => GridTracks::Fill(value.resolve(font)?),
    })
}

fn apply_column_gap(
    declared: css::DeclaredGap,
    style: &mut ComputedStyle,
    out_of_range: &mut Sampled,
    name: &str,
) {
    let validated = match declared {
        css::DeclaredGap::Normal => Some(crate::contracts::ColumnGap::normal()),
        css::DeclaredGap::Length(spacing) => crate::contracts::ColumnGap::try_length(spacing),
        css::DeclaredGap::Percent(fraction) => crate::contracts::ColumnGap::try_fraction(fraction),
    };
    match validated {
        Some(gap) => style.column_gap = gap,
        None => out_of_range.record(name),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SpecifiedDisplay {
    Hidden,
    Grid,

    Contents,
    Visible,
    ListItem,
}

impl SpecifiedDisplay {
    pub(super) fn settle_grid(self, style: &mut ComputedStyle) {
        use crate::contracts::{Display, FlexDirection, FlexJustify, FlexWrap, GridTracks};
        let columns = style.flex_container.grid_columns.take();
        if self != Self::Grid {
            return;
        }
        style.display = Display::Flex;
        let container = &mut style.flex_container;
        container.justify = FlexJustify::Start;
        if let Some(count) =
            columns.filter(|n| !matches!(n, GridTracks::Fixed(value) if value.get() == 1))
        {
            container.direction = FlexDirection::Row;
            container.wrap = FlexWrap::Grid(count);
        } else {
            container.direction = FlexDirection::Column;

            container.wrap = FlexWrap::Grid(GridTracks::Fixed(std::num::NonZeroU16::MIN));
        }
    }

    #[must_use]
    pub(super) fn is_hidden(self) -> bool {
        match self {
            Self::Hidden => true,
            Self::Grid | Self::Visible | Self::ListItem | Self::Contents => false,
        }
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "one arm per property, each a single assignment; the match covers every Property variant in one place"
)]
pub(super) fn apply(
    property: Property,
    style: &mut ComputedStyle,
    parent: &ComputedStyle,
    borders: &mut SpecifiedEdges,
    paint: &mut SpecifiedPaint,
    display_state: &mut SpecifiedDisplay,
    out_of_range: &mut Sampled,
) {
    match property {
        Property::Font(parts) => {
            for part in [
                Property::FontStyle(parts.style),
                Property::FontWeight(parts.weight),
                Property::LineHeight(parts.line_height),
                Property::SmallCaps(parts.caps),
                Property::FontFamily {
                    names: parts.names,
                    fallback: parts.fallback,
                },
            ] {
                apply(
                    part,
                    style,
                    parent,
                    borders,
                    paint,
                    display_state,
                    out_of_range,
                );
            }
        }

        Property::Color(specified) => {
            paint.foreground = Some(specified);
            paint.translucent_foreground = None;
        }
        Property::ColorTranslucent { colour, alpha } => {
            paint.foreground = None;
            paint.translucent_foreground = Some((colour, alpha));
        }

        Property::Background(value) => paint.background = Some(value),
        Property::BackgroundReset => {
            paint.background = None;
            paint.image = None;
            paint.unknown_image_geometry = false;
        }
        Property::BackgroundImage(refusal) => paint.image = refusal.map(ImageLayer::Refused),
        Property::RadialImage { image, shorthand } => {
            if shorthand {
                paint.background = None;
                paint.unknown_image_geometry = false;
            }

            paint.image = Some(if paint.unknown_image_geometry {
                ImageLayer::Refused("background (unresolved image geometry)".to_owned())
            } else {
                ImageLayer::Radial(image)
            });
        }
        Property::BackgroundShorthand(value) => {
            paint.image = if let css::BackgroundValue::Unhonourable(what) = &value {
                Some(ImageLayer::Refused(what.clone()))
            } else {
                None
            };
            paint.unknown_image_geometry = paint.image.is_some();
            paint.background = Some(value);
        }
        Property::Margin(edges) => style.set_margin_edges(edges),
        Property::Padding(edges) => style.padding = edges,
        Property::MarginSide(edge, value) => style.set_margin_side(edge, value),
        Property::PaddingSide(edge, value) => style.padding.set(edge, value),
        Property::MarginSides(sides) => {
            for (edge, value) in sides {
                style.set_margin_side(edge, value);
            }
        }
        Property::PaddingSides(sides) => {
            for (edge, value) in sides {
                style.padding.set(edge, value);
            }
        }
        Property::LineHeight(height) => match height {
            css::DeclaredLineHeight::Factor(factor) => {
                style.line_height = crate::contracts::Spacing::em(factor);
            }
            css::DeclaredLineHeight::Length(value) => match value.resolve(style.font_size) {
                Ok(length) => style.line_height = crate::contracts::Spacing::points(length.get()),
                Err(_) => out_of_range.record("line-height"),
            },
        },
        Property::TextIndent(spacing) => style.text_indent = spacing,

        Property::LetterSpacing(spacing) => {
            style.letter_spacing = spacing.unwrap_or(parent.letter_spacing);
        }
        Property::WordSpacing(spacing) => {
            style.word_spacing = spacing.unwrap_or(parent.word_spacing);
        }
        Property::ColumnCount(count) => style.column_count = count,
        Property::ColumnWidth(width) => style.column_width = width,
        Property::Columns(count, width) => {
            style.column_count = count;
            style.column_width = width;
        }
        Property::Width(width) => style.width = width,
        Property::Height(height) => style.height = height,
        Property::BoxSizing(value) => style.box_sizing = value,
        Property::BreakBefore(value) => style.page_breaks.before = value,
        Property::BreakAfter(value) => style.page_breaks.after = value,
        Property::BreakInside(value) => style.page_breaks.inside = value,
        Property::Orphans(count) => style.page_breaks.lines.orphans = count,
        Property::Widows(count) => style.page_breaks.lines.widows = count,
        Property::TextAlign(alignment) => style.text_align = alignment,

        Property::TextAlignMatchParent => style.text_align = parent.text_align,
        Property::TextAlignLast(alignment) => style.text_align_last = alignment,
        Property::EmptyCells(shown) => style.table.empty_cells = shown,
        Property::CaptionSide(side) => style.table.caption_side = side,
        Property::UnderlineOffset(offset) => style.underline_offset = offset,
        Property::FontFamily { names, fallback } => {
            style.font_families = names;
            style.font_family = fallback;
        }
        Property::FontFamilyOfParent => {
            style.font_families = parent.font_families.clone();
            style.font_family = parent.font_family;
        }
        Property::FontWeight(weight) => style.font_weight = weight,
        Property::FontStyle(font_style) => style.font_style = font_style,
        Property::Border(update) => borders.absorb(&update),
        Property::ColumnRule(declaration) => borders.rule.absorb(declaration, parent),
        Property::Outline(update) => borders
            .outline
            .absorb(css::RuleDeclaration::Update(update), parent),
        Property::OutlineOffset(offset) => borders.outline_offset = offset,
        Property::BorderRadius(spec) => style.border_radius = spec,
        Property::BorderCornerRadius(corner, spec) => style.border_radius.set(corner, spec),
        Property::BorderCollapse(model) => style.table.borders = model,
        Property::TableLayout(layout) => style.table.layout = layout,
        Property::BorderSpacing(across, down) => {
            style.table.spacing_across = across;
            style.table.spacing_down = down;
        }
        Property::DisplayGrid => *display_state = SpecifiedDisplay::Grid,
        Property::GridColumns(None) => style.flex_container.grid_columns = None,
        Property::GridColumns(Some(tracks)) => {
            if let Some(resolved) = grid_tracks(tracks, style.font_size) {
                style.flex_container.grid_columns = Some(resolved);
            } else {
                out_of_range.record("grid-template-columns");
            }
        }
        Property::DisplayNone => *display_state = SpecifiedDisplay::Hidden,
        Property::DisplayContents => *display_state = SpecifiedDisplay::Contents,
        Property::ListStyle(marker) => style.list.marker = marker,
        Property::ListStyleShorthand(marker, position, image) => {
            set_shorthand(style, marker, position, image);
        }
        Property::ListStylePosition(position) => style.list.position = position,
        Property::ListStyleImage(image) => style.list.image = image,
        Property::WhiteSpace(value) => style.white_space = value,
        Property::OverflowWrap(value) => style.overflow_wrap = value,
        Property::WordBreak(value) => style.word_break = value,

        Property::FontSize(_) | Property::Content(_) => {}
        Property::TextTransform(value) => style.text_transform = value,

        Property::Opacity(value) => style.opacity = value.unwrap_or(parent.opacity),
        Property::Visibility(value) => {
            style.visibility = value.unwrap_or(parent.visibility);
        }
        Property::MaxWidth(width) => style.max_width = width,
        Property::MinWidth(width) => style.min_width = width,
        Property::MinHeight(height) => style.min_height = height,
        Property::AspectRatio(ratio) => style.aspect_ratio = ratio,
        Property::TabSize(size) => style.tab_size = size,

        Property::Math(_) => out_of_range.record("internal: unsettled CSS math reached apply"),
        Property::Custom { .. } | Property::Deferred(_) => {
            out_of_range.record("internal: a custom property declaration reached apply");
        }
        Property::TextShadow(shadow) => style.text_shadow = shadow,
        Property::BoxShadow(shadows) => style.box_shadows = shadows,
        Property::SmallCaps(caps) => style.caps = caps,
        Property::Quotes(quotes) => style.quotes = quotes,
        Property::CounterReset(list) => style.counters.reset = list,
        Property::CounterIncrement(list) => style.counters.increment = list,
        Property::CounterSet(list) => style.counters.set = list,
        Property::ObjectPosition(value) => {
            style.object_position = value.unwrap_or(parent.object_position);
        }
        Property::ObjectFit(value) => style.object_fit = value.unwrap_or(parent.object_fit),
        Property::MaxHeight(height) => style.max_height = height,
        Property::TextLines(lines) => paint.lines = lines,

        Property::TextDecoration(value) => {
            paint.lines = value.lines;
            paint.decoration_colour = value.colour;
            paint.decoration_thickness = value.thickness;
            paint.decoration_style = value.style;
        }
        Property::TextDecorationColour(colour) => paint.decoration_colour = Some(colour),
        Property::TextDecorationThickness(thickness) => {
            paint.decoration_thickness = Some(thickness);
        }
        Property::TextDecorationStyle(style) => paint.decoration_style = style,
        Property::VerticalAlign(align) => {
            paint.vertical_align = align;
            paint.declared_align = Some(align);
        }
        Property::DisplayListItem => {
            *display_state = SpecifiedDisplay::ListItem;
            style.display = crate::contracts::Display::Block;
        }

        Property::Display(display) => {
            *display_state = SpecifiedDisplay::Visible;
            style.display = display;
        }
        Property::FlexContainer(update) => match update {
            FlexContainerUpdate::Wrap(value) => style.flex_container.wrap = value,
            FlexContainerUpdate::Flow(direction, wrap) => {
                style.flex_container.direction = direction;
                style.flex_container.wrap = wrap;
            }
            FlexContainerUpdate::Direction(value) => style.flex_container.direction = value,
            FlexContainerUpdate::Justify(value) => style.flex_container.justify = value,
            FlexContainerUpdate::AlignItems(value) => style.flex_container.align_items = value,
            FlexContainerUpdate::RowGap(value) => style.flex_container.row_gap = value,
            FlexContainerUpdate::ColumnGap(declared) => {
                apply_column_gap(declared, style, out_of_range, "column-gap");
            }
            FlexContainerUpdate::Gap(row, declared) => {
                style.flex_container.row_gap = row;
                apply_column_gap(declared, style, out_of_range, "gap");
            }
        },
        Property::FlexItem(update) => match update {
            FlexItemUpdate::Grow(value) => style.flex_item.grow = value,
            FlexItemUpdate::Shrink(value) => style.flex_item.shrink = value,
            FlexItemUpdate::Basis(value) => style.flex_item.basis = value,
            FlexItemUpdate::AlignSelf(value) => style.flex_item.align_self = value,
            FlexItemUpdate::Order(value) => style.flex_item.order = value,
            FlexItemUpdate::Flex {
                grow,
                shrink,
                basis,
            } => {
                style.flex_item.grow = grow;
                style.flex_item.shrink = shrink;
                style.flex_item.basis = basis;
            }
        },
    }
}

fn set_shorthand(
    style: &mut crate::contracts::ComputedStyle,
    marker: crate::contracts::ListStyleType,
    position: crate::contracts::ListPosition,
    image: crate::contracts::ListImage,
) {
    style.list.marker = marker;
    style.list.position = position;
    style.list.image = image;
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Specified {
    pub(super) width: crate::contracts::Spacing,
    pub(super) style: crate::contracts::BorderStyle,
    pub(super) colour: css::SpecifiedColour,
}

impl Default for Specified {
    fn default() -> Self {
        Self {
            width: crate::contracts::Spacing::points(3.0),
            style: crate::contracts::BorderStyle::None,
            colour: css::SpecifiedColour::CurrentColor,
        }
    }
}

impl Specified {
    pub(super) fn absorb(&mut self, components: css::BorderComponents) {
        if let Some(width) = components.width {
            self.width = width;
        }
        if let Some(style) = components.style {
            self.style = style;
        }
        if let Some(colour) = components.colour {
            self.colour = colour;
        }
    }

    pub(super) fn promote(
        self,
        font_size: crate::contracts::FontSize,
        current: crate::contracts::Rgb,
    ) -> crate::contracts::BorderSide {
        match self.style {
            crate::contracts::BorderStyle::None => crate::contracts::BorderSide::None,
            crate::contracts::BorderStyle::Solid => match self.width.resolve(font_size) {
                Ok(width) => {
                    crate::contracts::BorderSide::solid(width, self.colour.resolve(current))
                }

                Err(_) => crate::contracts::BorderSide::None,
            },
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum ImageLayer {
    Radial(crate::contracts::Radial),
    Refused(String),
}

#[derive(Debug, Clone, Default)]
pub(super) struct SpecifiedPaint {
    pub(super) foreground: Option<css::SpecifiedColour>,

    pub(super) translucent_foreground: Option<(crate::contracts::Rgb, f32)>,
    pub(super) background: Option<css::BackgroundValue>,

    pub(super) image: Option<ImageLayer>,

    unknown_image_geometry: bool,
    pub(super) lines: crate::contracts::DecorationLines,

    pub(super) decoration_colour: Option<css::SpecifiedColour>,
    pub(super) decoration_thickness: Option<css::DecorationThickness>,
    pub(super) decoration_style: crate::contracts::DecorationStyle,
    pub(super) vertical_align: crate::contracts::VerticalAlign,

    pub(super) declared_align: Option<crate::contracts::VerticalAlign>,
}

const MIN_INK_CONTRAST: f32 = 3.0;

enum Backing {
    Transparent,
    Colour(css::SpecifiedColour),
    Unhonourable(String),
}

pub(super) struct Paint {
    pub(super) colour: crate::contracts::Rgb,
    pub(super) surface: crate::contracts::Surface,
    pub(super) paints: bool,

    pub(super) backdrop_lost: bool,

    pub(super) ink_dropped: bool,

    pub(super) highlight: Option<crate::contracts::Rgb>,

    pub(super) refusal: Option<String>,
}

#[must_use]
fn paired_background(
    background: Option<css::BackgroundValue>,
    image_refusal: Option<String>,
) -> Option<css::BackgroundValue> {
    match image_refusal {
        Some(image) => {
            let reason = if let Some(css::BackgroundValue::Unhonourable(colour)) = &background
                && colour != &image
            {
                format!("{colour} and {image}")
            } else {
                image
            };
            Some(css::BackgroundValue::Unhonourable(reason))
        }
        None => background,
    }
}

impl Paint {
    fn radial(image: crate::contracts::Radial, foreground: crate::contracts::Rgb) -> Self {
        Paint {
            colour: foreground,
            surface: crate::contracts::Surface::Radial(image),
            paints: true,
            backdrop_lost: false,
            ink_dropped: false,
            highlight: None,
            refusal: None,
        }
    }
}

impl SpecifiedPaint {
    pub(super) fn promote(
        self,
        inherited: crate::contracts::Surface,
        inherited_colour: crate::contracts::Rgb,
        inherited_paints: bool,
        inherited_lost: bool,
        display: crate::contracts::Display,
        colours: crate::contracts::Colours,
    ) -> Paint {
        if colours == crate::contracts::Colours::Off {
            return Paint {
                colour: inherited_colour,
                surface: crate::contracts::Surface::Canvas,

                paints: inherited_paints || self.background.is_some() || self.image.is_some(),
                backdrop_lost: false,
                ink_dropped: false,
                highlight: None,
                refusal: None,
            };
        }

        let foreground = self.foreground.map_or(inherited_colour, |specified| {
            specified.resolve(inherited_colour)
        });

        let refusal = match self.image {
            Some(ImageLayer::Radial(image)) => {
                return Paint::radial(image, foreground);
            }
            Some(ImageLayer::Refused(reason)) => Some(reason),
            None => None,
        };
        let surface = paired_background(self.background, refusal);
        let background = surface.map(|value| match value {
            css::BackgroundValue::Translucent { .. } if inherited_lost => Backing::Unhonourable(
                "background: a translucent colour over a background not painted".to_owned(),
            ),
            css::BackgroundValue::Translucent { colour, alpha } => Backing::Colour(
                css::SpecifiedColour::Explicit(colour.over(alpha, inherited)),
            ),
            css::BackgroundValue::Colour(specified) => Backing::Colour(specified),
            css::BackgroundValue::Transparent => Backing::Transparent,
            css::BackgroundValue::Unhonourable(what) => Backing::Unhonourable(what),
        });

        let foreground = match self.translucent_foreground {
            Some((colour, alpha)) => {
                let behind = match background {
                    Some(Backing::Colour(css::SpecifiedColour::Explicit(own))) => {
                        crate::contracts::Surface::Colour(own)
                    }
                    Some(Backing::Colour(_) | Backing::Transparent | Backing::Unhonourable(_))
                    | None => inherited,
                };
                colour.over(alpha, behind)
            }
            None => foreground,
        };
        let refusal = match &background {
            None | Some(Backing::Transparent | Backing::Colour(_)) => None,

            Some(Backing::Unhonourable(what)) => Some(what.clone()),
        };

        let ink_dropped = refusal.is_none()
            && inherited_lost
            && (self.foreground.is_some() || self.translucent_foreground.is_some())
            && !matches!(background, Some(Backing::Colour(_)))
            && foreground.contrast_with(inherited.colour_or_canvas()) < MIN_INK_CONTRAST;
        let foreground = if ink_dropped {
            inherited_colour
        } else {
            foreground
        };
        match refusal {
            Some(what) => Paint {
                colour: inherited_colour,
                surface: inherited,
                paints: inherited_paints,
                backdrop_lost: true,
                ink_dropped: false,
                highlight: None,
                refusal: Some(what),
            },
            None if display == crate::contracts::Display::Inline => Paint {
                colour: foreground,
                surface: inherited,
                paints: inherited_paints,

                backdrop_lost: inherited_lost && !matches!(background, Some(Backing::Colour(_))),
                ink_dropped,
                highlight: match background {
                    Some(Backing::Colour(specified)) => Some(specified.resolve(foreground)),
                    None | Some(Backing::Transparent | Backing::Unhonourable(_)) => None,
                },
                refusal: None,
            },
            None => Paint {
                colour: foreground,
                highlight: None,
                surface: match background {
                    None | Some(Backing::Transparent | Backing::Unhonourable(_)) => inherited,
                    Some(Backing::Colour(specified)) => {
                        crate::contracts::Surface::Colour(specified.resolve(foreground))
                    }
                },
                paints: inherited_paints || background.is_some(),

                backdrop_lost: inherited_lost && !matches!(background, Some(Backing::Colour(_))),
                ink_dropped,
                refusal: None,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct SpecifiedRule {
    width: crate::contracts::Spacing,
    style: crate::contracts::RuleStyle,
    colour: css::SpecifiedColour,
}

impl Default for SpecifiedRule {
    fn default() -> Self {
        Self {
            width: css::RULE_MEDIUM_WIDTH,
            style: crate::contracts::RuleStyle::None,
            colour: css::SpecifiedColour::CurrentColor,
        }
    }
}

impl SpecifiedRule {
    fn absorb(&mut self, declaration: css::RuleDeclaration, parent: &ComputedStyle) {
        match declaration {
            css::RuleDeclaration::Update(update) => {
                self.width = update.width.unwrap_or(self.width);
                self.style = update.style.unwrap_or(self.style);
                self.colour = update.colour.unwrap_or(self.colour);
            }
            css::RuleDeclaration::Inherit(mask) => {
                let initial = Self::default();
                let from = parent.rule_parts.map_or(initial, |parts| Self {
                    width: crate::contracts::Spacing::points(parts.width),
                    style: parts.style,
                    colour: parts.colour.map_or(
                        css::SpecifiedColour::CurrentColor,
                        css::SpecifiedColour::Explicit,
                    ),
                });
                if mask.width {
                    self.width = from.width;
                }
                if mask.style {
                    self.style = from.style;
                }
                if mask.colour {
                    self.colour = from.colour;
                }
            }
        }
    }

    pub(super) fn parts(
        self,
        font_size: crate::contracts::FontSize,
    ) -> Result<crate::contracts::RuleParts, crate::contracts::Error> {
        Ok(crate::contracts::RuleParts {
            style: self.style,
            width: self.width.resolve(font_size)?.get(),
            colour: match self.colour {
                css::SpecifiedColour::Explicit(colour) => Some(colour),
                css::SpecifiedColour::CurrentColor => None,
            },
        })
    }

    pub(super) fn promote(
        self,
        font_size: crate::contracts::FontSize,
        current: crate::contracts::Rgb,
    ) -> Result<Option<crate::contracts::ColumnRule>, crate::contracts::Error> {
        let width = self.width.resolve(font_size)?.get();
        Ok(crate::contracts::ColumnRule::try_new(
            self.style,
            width,
            self.colour.resolve(current),
        ))
    }
}

impl SpecifiedRule {
    pub(super) fn promote_outline(
        self,
        offset: crate::contracts::Spacing,
        font_size: crate::contracts::FontSize,
        current: crate::contracts::Rgb,
    ) -> Result<Option<crate::contracts::BoxOutline>, crate::contracts::Error> {
        let width = self.width.resolve(font_size)?.get();
        let offset = offset.resolve(font_size)?.get();
        Ok(crate::contracts::BoxOutline::try_new(
            self.style,
            width,
            self.colour.resolve(current),
            offset,
        ))
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct SpecifiedEdges {
    pub(super) top: Specified,
    pub(super) right: Specified,
    pub(super) bottom: Specified,
    pub(super) left: Specified,
    pub(super) rule: SpecifiedRule,

    pub(super) outline: SpecifiedRule,
    pub(super) outline_offset: crate::contracts::Spacing,
}

impl SpecifiedEdges {
    pub(super) fn absorb(&mut self, update: &css::BorderUpdate) {
        use css::BorderSideName as Side;
        for (side, specified) in [
            (Side::Top, &mut self.top),
            (Side::Right, &mut self.right),
            (Side::Bottom, &mut self.bottom),
            (Side::Left, &mut self.left),
        ] {
            specified.absorb(update.side(side));
        }
    }

    pub(super) fn promote(
        self,
        font_size: crate::contracts::FontSize,
        current: crate::contracts::Rgb,
    ) -> crate::contracts::BorderEdges {
        crate::contracts::BorderEdges {
            top: self.top.promote(font_size, current),
            right: self.right.promote(font_size, current),
            bottom: self.bottom.promote(font_size, current),
            left: self.left.promote(font_size, current),
        }
    }
}
