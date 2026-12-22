use std::num::NonZeroU64;

use super::Embeddable;
use super::decode::{self, MAX_DECODED_RASTER_BYTES};
use crate::contracts::Error;

const fn refuse(what: &'static str) -> Error {
    Error::ImageRefused { what }
}

pub(crate) fn read_gif(bytes: &[u8]) -> Result<Embeddable, Error> {
    let broken = || refuse("a GIF that is cut short or does not decode");
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    options.set_memory_limit(
        NonZeroU64::new(MAX_DECODED_RASTER_BYTES)
            .map_or(gif::MemoryLimit::Unlimited, gif::MemoryLimit::Bytes),
    );
    let mut decoder = options.read_info(bytes).map_err(|_| broken())?;
    let (width, height) = (u32::from(decoder.width()), u32::from(decoder.height()));

    let size = decode::admit_canvas(width, height)?;
    let mut canvas = vec![0_u8; size];
    let across = usize::from(decoder.width()) * 4;
    {
        let frame = decoder
            .read_next_frame()
            .map_err(|_| broken())?
            .ok_or_else(|| refuse("a GIF with no picture in it"))?;
        let wide = usize::from(frame.width) * 4;
        let left = usize::from(frame.left) * 4;
        if wide > 0 {
            let rows = canvas.chunks_exact_mut(across).skip(usize::from(frame.top));
            for (to, from) in rows.zip(frame.buffer.chunks_exact(wide)) {
                if let Some(to) = to.get_mut(left..) {
                    for (to, from) in to.iter_mut().zip(from) {
                        *to = *from;
                    }
                }
            }
        }
    }
    let animated = matches!(decoder.next_frame_info(), Ok(Some(_)));
    decode::from_rgba(width, height, &canvas, false, animated)
}
