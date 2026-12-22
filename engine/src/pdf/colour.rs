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
