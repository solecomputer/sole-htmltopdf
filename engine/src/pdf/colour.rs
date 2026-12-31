use super::contracts::{Gray, Paint};
use crate::contracts::{OutputColours, Rgb};
use pdf_writer::Content;

#[must_use]
pub(crate) fn select(colour: Rgb, output: OutputColours) -> Paint {
    match output {
        OutputColours::Original => Paint::Original(colour),
        OutputColours::Grayscale => Paint::Grayscale(Gray::from_rgb(colour)),
    }
}

pub(crate) fn stroke(content: &mut Content, paint: Paint) {
    match paint {
        Paint::Original(colour) => {
            let (red, green, blue) = colour.channels();
            content.set_stroke_rgb(red, green, blue);
        }
        Paint::Grayscale(gray) => {
            content.set_stroke_gray(gray.get());
        }
    }
}

pub(crate) fn fill(content: &mut Content, paint: Paint) {
    match paint {
        Paint::Original(colour) => {
            let (red, green, blue) = colour.channels();
            content.set_fill_rgb(red, green, blue);
        }
        Paint::Grayscale(gray) => {
            content.set_fill_gray(gray.get());
        }
    }
}

fn channels(colour: Rgb) -> [f32; 3] {
    let (red, green, blue) = colour.channels();
    [red, green, blue]
}

pub(super) fn shading_name(start: Rgb, end: Rgb) -> Vec<u8> {
    let [red, green, blue] = channels(start).map(f32::to_bits);
    let [outer_red, outer_green, outer_blue] = channels(end).map(f32::to_bits);
    format!("Rad{red:08x}{green:08x}{blue:08x}{outer_red:08x}{outer_green:08x}{outer_blue:08x}")
        .into_bytes()
}

pub(super) fn shadings(
    pdf: &mut pdf_writer::Pdf,
    alloc: &mut pdf_writer::Ref,
    items: &[crate::contracts::DisplayItem],
    output: OutputColours,
) -> std::collections::BTreeMap<Vec<u8>, pdf_writer::Ref> {
    let mut resources = std::collections::BTreeMap::new();
    for item in items {
        let crate::contracts::DisplayItem::RadialFill { start, end, .. } = item else {
            continue;
        };
        resources
            .entry(shading_name(*start, *end))
            .or_insert_with(|| {
                let function = alloc.bump();
                let id = alloc.bump();
                {
                    let mut interpolation = pdf.exponential_function(function);
                    interpolation.domain([0.0, 1.0]).n(1.0);
                    match output {
                        OutputColours::Original => {
                            interpolation.c0(channels(*start)).c1(channels(*end));
                        }
                        OutputColours::Grayscale => {
                            interpolation
                                .c0([Gray::from_rgb(*start).get()])
                                .c1([Gray::from_rgb(*end).get()]);
                        }
                    }
                }
                let mut shading = pdf.function_shading(id);
                shading
                    .shading_type(pdf_writer::types::FunctionShadingType::Radial)
                    .coords([0.0, 0.0, 0.0, 0.0, 0.0, 1.0])
                    .extend([true, true])
                    .function(function);
                match output {
                    OutputColours::Original => shading.color_space().device_rgb(),
                    OutputColours::Grayscale => shading.color_space().device_gray(),
                }
                id
            });
    }
    resources
}
