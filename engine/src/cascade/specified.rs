use super::{ComputedStyle, FlexContainerUpdate, FlexItemUpdate, FontSize, Property, Sampled, css};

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
    Visible,
    ListItem,
}

impl SpecifiedDisplay {
    #[must_use]
    pub(super) fn is_hidden(self) -> bool {
        match self {
            Self::Hidden => true,
            Self::Visible | Self::ListItem => false,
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
        Property::FontSize(spacing) => {
            match spacing
                .resolve(parent.font_size)
                .and_then(|length| FontSize::try_new(length.get()))
            {
                Ok(resolved) => style.font_size = resolved,

                Err(_) => out_of_range.record("font-size"),
            }
        }

        Property::Color(specified) => paint.foreground = Some(specified),

        Property::Background(value) => paint.background = Some(value),
        Property::Margin(edges) => style.set_margin_edges(edges),
        Property::Padding(edges) => style.padding = edges,
        Property::MarginSide(edge, value) => style.set_margin_side(edge, value),
        Property::PaddingSide(edge, value) => style.padding.set(edge, value),
        Property::LineHeight(spacing) => style.line_height = spacing,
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
        Property::BorderCollapse(model) => style.table.borders = model,
        Property::BorderSpacing(across, down) => {
            style.table.spacing_across = across;
            style.table.spacing_down = down;
        }
        Property::DisplayNone => *display_state = SpecifiedDisplay::Hidden,
        Property::ListStyle(marker) => style.list.marker = marker,
        Property::ListStyleShorthand(marker, position, image) => {
            set_shorthand(style, marker, position, image);
        }
        Property::ListStylePosition(position) => style.list.position = position,
        Property::ListStyleImage(image) => style.list.image = image,
        Property::WhiteSpace(value) => style.white_space = value,
        Property::MaxWidth(width) => style.max_width = width,
        Property::MinWidth(width) => style.min_width = width,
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
            FlexContainerUpdate::Nowrap => {}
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

#[derive(Debug, Clone, Default)]
pub(super) struct SpecifiedPaint {
    pub(super) foreground: Option<css::SpecifiedColour>,
    pub(super) background: Option<css::BackgroundValue>,
    pub(super) lines: crate::contracts::DecorationLines,

    pub(super) decoration_colour: Option<css::SpecifiedColour>,
    pub(super) decoration_thickness: Option<css::DecorationThickness>,
    pub(super) decoration_style: crate::contracts::DecorationStyle,
    pub(super) vertical_align: crate::contracts::VerticalAlign,

    pub(super) declared_align: Option<crate::contracts::VerticalAlign>,
}

pub(super) struct Paint {
    pub(super) colour: crate::contracts::Rgb,
    pub(super) surface: crate::contracts::Surface,
    pub(super) paints: bool,

    pub(super) highlight: Option<crate::contracts::Rgb>,

    pub(super) refusal: Option<String>,
}

impl SpecifiedPaint {
    pub(super) fn promote(
        self,
        inherited: crate::contracts::Surface,
        inherited_colour: crate::contracts::Rgb,
        inherited_paints: bool,
        display: crate::contracts::Display,
        colours: crate::contracts::Colours,
    ) -> Paint {
        if colours == crate::contracts::Colours::Off {
            return Paint {
                colour: inherited_colour,
                surface: crate::contracts::Surface::Canvas,

                paints: inherited_paints || self.background.is_some(),
                highlight: None,
                refusal: None,
            };
        }

        let foreground = self.foreground.map_or(inherited_colour, |specified| {
            specified.resolve(inherited_colour)
        });

        let refusal = match &self.background {
            None | Some(css::BackgroundValue::Transparent | css::BackgroundValue::Colour(_)) => {
                None
            }

            Some(css::BackgroundValue::Unhonourable(what)) => Some(what.clone()),
        };
        match refusal {
            Some(what) => Paint {
                colour: inherited_colour,
                surface: inherited,
                paints: inherited_paints,
                highlight: None,
                refusal: Some(what),
            },
            None if display == crate::contracts::Display::Inline => Paint {
                colour: foreground,
                surface: inherited,
                paints: inherited_paints,
                highlight: match self.background {
                    Some(css::BackgroundValue::Colour(specified)) => {
                        Some(specified.resolve(foreground))
                    }
                    None
                    | Some(
                        css::BackgroundValue::Transparent | css::BackgroundValue::Unhonourable(_),
                    ) => None,
                },
                refusal: None,
            },
            None => Paint {
                colour: foreground,
                highlight: None,
                surface: match self.background {
                    None
                    | Some(
                        css::BackgroundValue::Transparent | css::BackgroundValue::Unhonourable(_),
                    ) => inherited,
                    Some(css::BackgroundValue::Colour(specified)) => {
                        crate::contracts::Surface::Colour(specified.resolve(foreground))
                    }
                },
                paints: inherited_paints || self.background.is_some(),
                refusal: None,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct SpecifiedEdges {
    pub(super) top: Specified,
    pub(super) right: Specified,
    pub(super) bottom: Specified,
    pub(super) left: Specified,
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
