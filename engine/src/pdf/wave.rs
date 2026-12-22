use crate::contracts::{OutputColours, PdfBand, Rgb, WaveRibbon};
use pdf_writer::Content;

pub(super) fn fill(
    content: &mut Content,
    ribbon: WaveRibbon,
    clip: Option<PdfBand>,
    colour: Rgb,
    output_colours: OutputColours,
) {
    let paint = super::colour::select(colour, output_colours);
    let half_extent = f32::midpoint(ribbon.amplitude.get(), ribbon.thickness.get());
    let (bottom, height) = match clip {
        Some(band) => (band.y.get(), band.height.get()),
        None => (ribbon.centre.get() - half_extent, 2.0 * half_extent),
    };
    content.save_state();
    content.rect(ribbon.x.get(), bottom, ribbon.width.get(), height);
    content.clip_nonzero();
    content.end_path();
    super::colour::fill(content, paint);
    outline(content, &ribbon);
    content.fill_nonzero();
    content.restore_state();
}

fn outline(content: &mut Content, ribbon: &WaveRibbon) {
    let half_wave = ribbon.wavelength.get() / 2.0;
    let reach = ribbon.amplitude.get() / 2.0;
    let half_thickness = ribbon.thickness.get() / 2.0;
    let extremum = |k: f32, shift: f32| {
        let side = if k.rem_euclid(2.0) < 1.0 {
            reach
        } else {
            -reach
        };
        (k * half_wave, ribbon.centre.get() + side + shift)
    };

    let first = (ribbon.x.get() / half_wave).floor();
    let end = ((ribbon.x.get() + ribbon.width.get()) / half_wave).ceil();
    let (x, y) = extremum(first, half_thickness);
    content.move_to(x, y);
    let mut k = first;
    while k < end {
        half_wave_to(
            content,
            extremum(k, half_thickness),
            extremum(k + 1.0, half_thickness),
        );
        k += 1.0;
    }
    let (x, y) = extremum(end, -half_thickness);
    content.line_to(x, y);
    let mut k = end - 1.0;
    while k >= first {
        half_wave_to(
            content,
            extremum(k + 1.0, -half_thickness),
            extremum(k, -half_thickness),
        );
        k -= 1.0;
    }
    content.close_path();
}

fn half_wave_to(content: &mut Content, from: (f32, f32), to: (f32, f32)) {
    let mid = f32::midpoint(from.0, to.0);
    content.cubic_to(mid, from.1, mid, to.1, to.0, to.1);
}
