use std::io::Cursor;

use super::Embeddable;
use super::decode::{self, MAX_DECODED_RASTER_BYTES};
use super::orientation::{ExifTurn, from_chunk};
use crate::contracts::Error;

const fn refuse(what: &'static str) -> Error {
    Error::ImageRefused { what }
}

pub(crate) fn read_webp(bytes: &[u8]) -> Result<Embeddable, Error> {
    let broken = || refuse("a WebP that is cut short or does not decode");
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|_| broken())?;
    let (width, height) = decoder.dimensions();

    let canvas = decode::admit_canvas(width, height)?;
    if !lossy_sizes_agree(bytes, (width, height)) {
        return Err(refuse(
            "a WebP whose compressed picture is not the size the file declares",
        ));
    }
    decoder.set_memory_limit(usize::try_from(MAX_DECODED_RASTER_BYTES).map_err(|_| broken())?);
    let size = decoder.output_buffer_size().ok_or_else(broken)?;
    if size > canvas {
        return Err(broken());
    }
    let mut pixels = vec![0_u8; size];
    decoder.read_image(&mut pixels).map_err(|_| broken())?;
    if !decoder.has_alpha() {
        let (colours, _) = pixels.as_chunks::<3>();
        pixels = colours
            .iter()
            .flat_map(|[red, green, blue]| [*red, *green, *blue, 0xFF])
            .collect();
    }
    let profile = matches!(decoder.icc_profile(), Ok(Some(_)));
    decode::from_rgba(width, height, &pixels, profile, decoder.is_animated())
        .map(|picture| picture.turned(exif_turn(bytes)))
}

fn exif_turn(bytes: &[u8]) -> ExifTurn {
    let mut turn = None;
    let mut at = 12;
    while let Some((tag, length, data)) = chunk_at(bytes, at) {
        if &tag == b"EXIF" {
            let read = match data.get(..length) {
                Some(payload) => from_chunk(payload),
                None => ExifTurn::Unreadable,
            };
            turn = Some(match turn {
                None => read,
                Some(_) => ExifTurn::Unreadable,
            });
        }
        at = after(at, length);
    }
    turn.unwrap_or(ExifTurn::NotStated)
}

fn chunk_at(bytes: &[u8], at: usize) -> Option<([u8; 4], usize, &[u8])> {
    let head = bytes.get(at..)?;
    let (tag, head) = head.split_first_chunk::<4>()?;
    let (length, data) = head.split_first_chunk::<4>()?;
    let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
    Some((*tag, length, data))
}

fn after(at: usize, length: usize) -> usize {
    at.saturating_add(8)
        .saturating_add(length)
        .saturating_add(length % 2)
}

fn lossy_sizes_agree(bytes: &[u8], canvas: (u32, u32)) -> bool {
    let mut at = 12;
    while let Some((tag, length, data)) = chunk_at(bytes, at) {
        if &tag == b"VP8 " && !is_key_frame_of(data, canvas) {
            return false;
        }
        if &tag == b"ANMF" {
            let side = |from: usize| match data.get(from..from + 3) {
                Some(&[a, b, c]) => u32::from_le_bytes([a, b, c, 0]) + 1,
                _ => 0,
            };
            let frame = (side(6), side(9));
            let end = after(at, length);

            let mut inner = at.saturating_add(24);
            while inner < end {
                let Some((tag, length, data)) = chunk_at(bytes, inner) else {
                    break;
                };
                if &tag != b"ALPH" && &tag != b"VP8L" && !is_key_frame_of(data, frame) {
                    return false;
                }
                inner = after(inner, length);
            }
        }
        at = after(at, length);
    }
    true
}

fn is_key_frame_of(data: &[u8], (width, height): (u32, u32)) -> bool {
    match data.get(..10) {
        Some(&[first, _, _, 0x9D, 0x01, 0x2A, w0, w1, h0, h1]) => {
            let side = |low, high| u32::from(u16::from_le_bytes([low, high]) & 0x3FFF);
            first & 1 == 0 && side(w0, w1) == width && side(h0, h1) == height
        }
        _ => false,
    }
}
