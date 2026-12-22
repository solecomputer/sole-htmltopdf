use super::decode::{MAX_DECODED_RASTER_BYTES, compress};
use super::{
    AdobeMarks, ColourSpace, Depth, Embeddable, Frame, MAX_IMAGE_DIMENSION, Orientation, Payload,
    admit_geometry,
};
use crate::contracts::Error;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace as ZuneColourSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

const OUTPUT_BYTES_PER_PIXEL: u64 = 3;

const FRAME_COMPONENTS: usize = 4;

const COEFFICIENT_BYTES_PER_PIXEL: u64 = 8;

const MANY_ADOBE: &str = "a CMYK JPEG with more than one Adobe marker: its colour transform is \
                          ambiguous";

const LATE_ADOBE: &str = "a CMYK JPEG whose Adobe marker follows its image data: a reader may \
                          apply it late";

const SHORT_ADOBE: &str = "a CMYK JPEG whose Adobe marker is too short to carry its colour \
                           transform";

const UNKNOWN_TRANSFORM: &str = "a CMYK JPEG whose Adobe colour transform is neither CMYK nor \
                                 YCCK";

const UNREADABLE: &str = "a CMYK JPEG the decoder could not read";

const READS_DIFFERENTLY: &str = "a CMYK JPEG whose frame or colour transform the decoder reads \
                                 differently from this reader";

const TOO_LARGE: &str = "a CMYK JPEG too large to decode within the decoded-raster ceiling";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transform {
    Cmyk,

    Ycck,
}

impl Transform {
    const fn decoder_space(self) -> ZuneColourSpace {
        match self {
            Self::Cmyk => ZuneColourSpace::CMYK,
            Self::Ycck => ZuneColourSpace::YCCK,
        }
    }
}

fn transform_of(adobe: AdobeMarks) -> Result<Transform, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    match adobe.count {
        0 => Ok(Transform::Cmyk),
        1 if adobe.late => Err(refuse(LATE_ADOBE)),
        1 if adobe.short => Err(refuse(SHORT_ADOBE)),
        1 => match adobe.transform {
            Some(0) => Ok(Transform::Cmyk),
            Some(2) => Ok(Transform::Ycck),
            Some(_) | None => Err(refuse(UNKNOWN_TRANSFORM)),
        },
        _ => Err(refuse(MANY_ADOBE)),
    }
}

pub(super) fn admit(
    bytes: &[u8],
    frame: &Frame,
    adobe: AdobeMarks,
    icc: bool,
    scans: usize,
    first_scan_components: usize,
    irregular_header: bool,
) -> Result<Embeddable, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };

    if irregular_header {
        return Err(refuse(READS_DIFFERENTLY));
    }
    let transform = transform_of(adobe)?;
    let (width, height) = admit_geometry(frame.width, frame.height, ColourSpace::Rgb)?;

    let pixels = u64::from(width) * u64::from(height);
    let holds_coefficients =
        frame.progressive || scans > 1 || first_scan_components != FRAME_COMPONENTS;
    let per_pixel = if holds_coefficients {
        OUTPUT_BYTES_PER_PIXEL + COEFFICIENT_BYTES_PER_PIXEL
    } else {
        OUTPUT_BYTES_PER_PIXEL
    };
    let charged = pixels
        .checked_mul(per_pixel)
        .ok_or_else(|| refuse(TOO_LARGE))?;
    if charged > MAX_DECODED_RASTER_BYTES {
        return Err(refuse(TOO_LARGE));
    }

    let rgb = decode_rgb(bytes, width, height, frame.progressive, transform)?;
    Ok(Embeddable {
        width,
        height,
        colour: ColourSpace::Rgb,
        payload: Payload::Raster(Depth::Eight),
        bytes: compress(&rgb),
        alpha: None,
        profile_ignored: icc,
        animated: false,
        orientation: Orientation::Upright,
        orientation_unread: false,
        cmyk_converted: true,
    })
}

fn decode_rgb(
    bytes: &[u8],
    width: u16,
    height: u16,
    progressive: bool,
    transform: Transform,
) -> Result<Vec<u8>, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    let options = DecoderOptions::new_safe()
        .set_max_width(usize::from(MAX_IMAGE_DIMENSION))
        .set_max_height(usize::from(MAX_IMAGE_DIMENSION))
        .set_strict_mode(true)
        .jpeg_set_out_colorspace(ZuneColourSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().map_err(|_| refuse(UNREADABLE))?;
    let info = decoder.info().ok_or_else(|| refuse(UNREADABLE))?;

    if info.width != width
        || info.height != height
        || usize::from(info.components) != FRAME_COMPONENTS
        || decoder.input_colorspace() != Some(transform.decoder_space())
        || info.sof.is_progressive() != progressive
    {
        return Err(refuse(READS_DIFFERENTLY));
    }

    let expected = u64::from(width) * u64::from(height) * OUTPUT_BYTES_PER_PIXEL;
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| refuse(UNREADABLE))?;
    if u64::try_from(size).ok() != Some(expected) {
        return Err(refuse(READS_DIFFERENTLY));
    }
    let mut rgb = vec![0_u8; size];
    decoder
        .decode_into(&mut rgb)
        .map_err(|_| refuse(UNREADABLE))?;
    Ok(rgb)
}
