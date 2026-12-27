use crate::contracts::{ComputedStyle, DecorationStyle, Length, LineStyle, Spacing};
use crate::css::{DecorationThickness, Sampled, SpecifiedColour};

pub(super) fn line_style(
    style: &mut ComputedStyle,
    colour: Option<SpecifiedColour>,
    thickness: Option<DecorationThickness>,
    drawn: DecorationStyle,
    translated: &mut Sampled,
) -> LineStyle {
    let thickness = match thickness {
        None | Some(DecorationThickness::Auto) => None,
        Some(DecorationThickness::Length(spacing)) => {
            let resolved = spacing.resolve(style.font_size).ok();
            if resolved.is_none() {
                translated.record(
                    "text-decoration-thickness: the length could not be resolved; the default thickness is drawn",
                );
            }
            resolved
        }
    };
    let offset: Option<Length> = style
        .underline_offset
        .and_then(|spacing| spacing.resolve(style.font_size).ok());
    style.underline_offset = offset.map(|length| Spacing::points(length.get()));
    LineStyle {
        colour: colour.map_or(style.colour, |colour| colour.resolve(style.colour)),
        thickness,
        style: drawn,
        underline_offset: offset,
    }
}
