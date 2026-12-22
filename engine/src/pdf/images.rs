use crate::contracts::{DisplayItem, DisplayList, OutputColours, Warning};
use pdf_writer::types::Predictor;
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Ref};

pub(crate) type NamedImage = (usize, Ref, Vec<u8>, crate::image::Orientation);

#[allow(
    clippy::many_single_char_names,
    reason = "a PDF matrix is named a to f by the specification"
)]
pub(crate) fn draw_image(
    content: &mut Content,
    name: Name<'_>,
    x: crate::contracts::Length,
    y: crate::contracts::Length,
    width: crate::contracts::Length,
    height: crate::contracts::Length,
    orientation: crate::image::Orientation,
) {
    content.save_state();

    let [a, b, c, d, e, f] = orientation.unit_matrix();
    let (wide, high) = (width.get(), height.get());
    content.transform([
        wide * a,
        high * b,
        wide * c,
        high * d,
        x.get() + wide * e,
        y.get() + high * f,
    ]);
    content.x_object(name);
    content.restore_state();
}

fn bits_of(payload: crate::image::Payload) -> i32 {
    use crate::image::{Depth, Payload};
    match payload {
        Payload::PngIdat(Depth::Sixteen) | Payload::Raster(Depth::Sixteen) => 16,
        Payload::PngIdat(Depth::Eight) | Payload::Raster(Depth::Eight) | Payload::JpegFile => 8,
    }
}

pub(crate) fn write_image_xobject(
    pdf: &mut Pdf,
    id: Ref,
    mask: Option<Ref>,
    image: &crate::image::Embeddable,
) {
    if let (Some(mask), Some(alpha)) = (mask, image.alpha()) {
        let mut soft = pdf.image_xobject(mask, alpha);
        soft.width(i32::from(image.width()))
            .height(i32::from(image.height()))
            .bits_per_component(bits_of(image.payload()));
        soft.color_space().device_gray();
        soft.filter(Filter::FlateDecode);
    }
    let mut xobject = pdf.image_xobject(id, image.bytes());
    let bits = bits_of(image.payload());
    xobject
        .width(i32::from(image.width()))
        .height(i32::from(image.height()))
        .bits_per_component(bits);
    if let Some(mask) = mask {
        xobject.s_mask(mask);
    }
    match image.colour() {
        crate::image::ColourSpace::Gray => xobject.color_space().device_gray(),
        crate::image::ColourSpace::Rgb => xobject.color_space().device_rgb(),
    }
    match image.payload() {
        crate::image::Payload::JpegFile => {
            xobject.filter(Filter::DctDecode);
        }
        crate::image::Payload::Raster(_) => {
            xobject.filter(Filter::FlateDecode);
        }
        crate::image::Payload::PngIdat(_) => {
            xobject.filter(Filter::FlateDecode);
            xobject
                .decode_parms()
                .predictor(Predictor::PngOptimum)
                .colors(i32::from(image.colour().components()))
                .bits_per_component(bits)
                .columns(i32::from(image.width()));
        }
    }
    xobject.finish();
}

pub(crate) fn images_used(list: &DisplayList) -> Vec<usize> {
    let mut used: Vec<usize> = Vec::new();
    for page in &list.pages {
        for item in &page.items {
            if let DisplayItem::Image { asset, .. } = item
                && !used.contains(asset)
            {
                used.push(*asset);
            }
        }
    }
    used
}

#[must_use]
pub(crate) fn grayscale_image_warning(
    drawn: &[usize],
    assets: &crate::contracts::Assets,
    output_colours: OutputColours,
) -> Option<Warning> {
    match output_colours {
        OutputColours::Original => None,
        OutputColours::Grayscale => {
            let count = drawn
                .iter()
                .filter_map(|asset| assets.get(crate::contracts::AssetId::from_index(*asset)))
                .filter(|image| matches!(image.colour(), crate::image::ColourSpace::Rgb))
                .count();
            if count == 0 {
                None
            } else {
                Some(Warning::GrayscaleImagesUnchanged { count })
            }
        }
    }
}
