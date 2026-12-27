use super::contracts::{ImageAcquisition, Skipped, UsedImageSize};
use crate::contracts::POINTS_PER_PIXEL;

#[allow(
    missing_debug_implementations,
    reason = "holds a trait object; there is nothing to print but the geometry"
)]
#[derive(Clone, Copy)]
pub(crate) struct World<'a> {
    pub(crate) host: &'a dyn crate::contracts::RenderHost,
    pub(crate) base: Option<&'a std::path::Path>,
    pub(crate) images: crate::contracts::Images,

    pub(crate) container: f32,

    pub(crate) usable: f32,
}

pub(crate) fn resolve_tree(
    node: &mut crate::contracts::BoxNode,
    world: &World<'_>,
    acquisition: &mut impl ImageAcquisition,
    skipped: &mut Vec<Skipped>,
) {
    if let crate::contracts::InlineContent::Replaced(request) = &node.content {
        let request = request.clone();
        node.content = match settle(&request, world.base, world, acquisition) {
            Ok(placed) => crate::contracts::InlineContent::Placed(placed),
            Err(cause) => {
                skipped.push(cause);
                fallback_for(request.alt)
            }
        };
    }
    for child in &mut node.children {
        resolve_tree(child, world, acquisition, skipped);
    }
}

pub(crate) fn resolve_markers(
    node: &mut crate::contracts::BoxNode,
    world: &World<'_>,
    acquisition: &mut impl ImageAcquisition,
    skipped: &mut Vec<Skipped>,
) {
    if let Some(marker) = node.marker.take() {
        node.marker = match marker.content {
            crate::contracts::MarkerContent::Pending {
                request,
                base,
                fallback,
            } => match settle(&request, base.as_deref().or(world.base), world, acquisition) {
                Ok(placed) => Some(crate::contracts::BoxMarker {
                    content: crate::contracts::MarkerContent::Placed(placed),
                    placement: marker.placement,
                }),
                Err(cause) => {
                    skipped.push(cause);
                    fallback.map(|glyph| crate::contracts::BoxMarker {
                        content: crate::contracts::MarkerContent::Glyph(glyph),
                        placement: marker.placement,
                    })
                }
            },
            content @ (crate::contracts::MarkerContent::Glyph(_)
            | crate::contracts::MarkerContent::Placed(_)) => Some(crate::contracts::BoxMarker {
                content,
                placement: marker.placement,
            }),
        };
    }
    for child in &mut node.children {
        resolve_markers(child, world, acquisition, skipped);
    }
}

fn settle(
    request: &crate::contracts::ImageRequest,
    base: Option<&std::path::Path>,
    world: &World<'_>,
    acquisition: &mut impl ImageAcquisition,
) -> Result<crate::contracts::PlacedImage, Skipped> {
    if world.images == crate::contracts::Images::Off {
        return Err(Skipped::Disabled);
    }
    acquisition.resolve(&request.source, world.host, base);
    match acquisition.outcome(&request.source, base) {
        Some(Ok(id)) => {
            let image = acquisition
                .image(id)
                .map(crate::image::Embeddable::shown_size);
            match image {
                Some((pixels_wide, pixels_high)) => {
                    let used = used_size(request, pixels_wide, pixels_high, world);
                    Ok(crate::contracts::PlacedImage {
                        asset: id.index(),
                        natural: (pixels_from(pixels_wide), pixels_from(pixels_high)),
                        width: used.width,
                        height: used.height,
                        acquired_scale: used.scale,
                    })
                }
                None => Err(Skipped::Refused(
                    "the resolved image was not in its asset table",
                )),
            }
        }
        Some(Err(cause)) => Err(cause),
        None => Err(Skipped::Refused(
            "the acquisition service did not retain its outcome",
        )),
    }
}

fn fallback_for(alt: Option<String>) -> crate::contracts::InlineContent {
    match alt.filter(|alt| !alt.is_empty()) {
        Some(alt) => crate::contracts::InlineContent::Text(alt),
        None => crate::contracts::InlineContent::Empty,
    }
}

pub(crate) fn used_size(
    request: &crate::contracts::ImageRequest,
    pixels_wide: u16,
    pixels_high: u16,
    world: &World<'_>,
) -> UsedImageSize {
    let intrinsic_w = pixels_from(pixels_wide);
    let intrinsic_h = pixels_from(pixels_high);
    let (mut width, mut height) = match (request.width, request.height) {
        (Some(w), Some(h)) => (w * POINTS_PER_PIXEL, h * POINTS_PER_PIXEL),
        (Some(w), None) => {
            let w = w * POINTS_PER_PIXEL;
            (w, w * intrinsic_h / intrinsic_w.max(f32::EPSILON))
        }
        (None, Some(h)) => {
            let h = h * POINTS_PER_PIXEL;
            (h * intrinsic_w / intrinsic_h.max(f32::EPSILON), h)
        }
        (None, None) => (intrinsic_w, intrinsic_h),
    };
    let scale = 1.0_f32
        .min(world.container / width.max(f32::EPSILON))
        .min(world.usable / height.max(f32::EPSILON));
    if scale < 1.0 {
        width *= scale;
        height *= scale;
    }

    UsedImageSize {
        width,
        height,
        scale,
    }
}

fn pixels_from(pixels: u16) -> f32 {
    f32::from(pixels) * POINTS_PER_PIXEL
}
