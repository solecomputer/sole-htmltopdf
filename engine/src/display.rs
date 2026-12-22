use crate::bookmarks::BookmarkItem;
use crate::contracts::{
    ClassFrames, DisplayItem, DisplayList, DisplayPage, Error, FontSize, Length, LinkTarget,
    PageSize, Pages, PdfDestination, PdfLinkTarget, Scale,
};
use crate::fragments::{FragmentDestination, FragmentDestinations, PagePosition};
use crate::space::{scale_extent, to_physical, to_physical_across};

pub(crate) fn build(
    pages: Pages,
    physical_page: PageSize,
    layout_left: Length,
    output: Scale,
    destinations: &FragmentDestinations,
    bookmarks: Vec<BookmarkItem<PagePosition>>,
) -> Result<DisplayList, Error> {
    let page_size = physical_page;
    let page_height = page_size.height().get();
    let page_width = page_size.width();
    let canvas = pages.canvas;
    let frames = pages.frames;

    let mut display_pages = Vec::with_capacity(pages.pages.len());
    for (index, page) in pages.pages.into_iter().enumerate() {
        let anchor = page_anchor(frames, index);
        let (anchor_x, anchor_y) = anchor;
        let links = map_links(
            page.links,
            page_size,
            layout_left,
            anchor,
            frames,
            output,
            destinations,
        )?;
        let mut items = Vec::with_capacity(page.fragments.len());
        for fragment in page.fragments {
            paint_fragment(
                fragment,
                layout_left,
                anchor,
                output,
                page_height,
                &mut items,
            )?;
        }

        let mut ordered = Vec::with_capacity(
            page.backdrops.len()
                + page.bands.len()
                + page.decorations.len()
                + page.images.len()
                + items.len(),
        );

        if let Some(colour) = canvas {
            ordered.push(DisplayItem::Rect {
                x: Length::try_new(0.0, "the canvas's x")?,
                y: Length::try_new(0.0, "the canvas's y")?,
                width: page_width,
                height: Length::try_new(page_height, "the canvas's height")?,
                colour,
            });
        }

        for rect in page
            .backdrops
            .into_iter()
            .chain(page.bands)
            .chain(page.decorations)
        {
            ordered.push(rect_item(rect, anchor, layout_left, output, page_height)?);
        }

        for picture in page.images {
            let top = to_physical(anchor_y, picture.y, output);
            let height = scale_extent(picture.height, output);
            let bottom = page_height - (top + height);
            ordered.push(DisplayItem::Image {
                asset: picture.asset,
                x: Length::try_new(
                    to_physical_across(layout_left, anchor_x, picture.x, output),
                    "mapping an image's x to physical space",
                )?,
                y: Length::try_new(bottom, "flipping an image to PDF coordinates")?,
                width: Length::try_new(
                    scale_extent(picture.width, output),
                    "scaling an image's width",
                )?,
                height: Length::try_new(height, "scaling an image's height")?,
            });
        }

        for vector in page.vectors {
            ordered.push(vector_item(
                vector,
                anchor,
                layout_left,
                page_height,
                output,
            )?);
        }

        ordered.extend(items);
        flip_furniture(page.furniture, page_height, &mut ordered)?;
        display_pages.push(DisplayPage {
            items: ordered,
            links,
        });
    }

    let bookmarks = map_bookmarks(bookmarks, page_size, layout_left, frames, output)?;
    Ok(DisplayList {
        pages: display_pages,
        page_size,
        bookmarks,
    })
}

fn map_bookmarks(
    items: Vec<BookmarkItem<PagePosition>>,
    page: PageSize,
    layout_left: Length,
    frames: ClassFrames,
    output: Scale,
) -> Result<Vec<BookmarkItem<PdfDestination>>, Error> {
    items
        .into_iter()
        .map(|item| {
            let destination = map_destination(
                FragmentDestination::Position(item.destination),
                page,
                layout_left,
                frames,
                output,
            )?;
            Ok(BookmarkItem {
                title: item.title,
                destination,
                children: map_bookmarks(item.children, page, layout_left, frames, output)?,
            })
        })
        .collect()
}

fn vector_item(
    vector: crate::contracts::PlacedVector,
    (anchor_x, anchor_y): (Length, Length),
    layout_left: Length,
    page_height: f32,
    output: Scale,
) -> Result<DisplayItem, Error> {
    let top = to_physical(anchor_y, vector.y, output);
    let height = scale_extent(vector.height, output);
    let bottom = page_height - (top + height);
    Ok(DisplayItem::Vector {
        graphic: vector.graphic,
        x: Length::try_new(
            to_physical_across(layout_left, anchor_x, vector.x, output),
            "mapping a vector's x to physical space",
        )?,
        y: Length::try_new(bottom, "flipping a vector to PDF coordinates")?,
        width: Length::try_new(
            scale_extent(vector.width, output),
            "scaling a vector's width",
        )?,
        height: Length::try_new(height, "scaling a vector's height")?,
    })
}

fn paint_fragment(
    fragment: crate::contracts::PlacedFragment,
    layout_left: Length,
    (anchor_x, anchor_y): (Length, Length),
    output: Scale,
    page_height: f32,
    items: &mut Vec<DisplayItem>,
) -> Result<(), Error> {
    let baseline = page_height - to_physical(anchor_y, fragment.y, output);
    let x = to_physical_across(layout_left, anchor_x, fragment.x, output);

    let font_size = output.get() * fragment.font_size.get();

    let drawn = fragment
        .rules
        .as_ref()
        .and_then(crate::contracts::TextRules::shape)
        .filter(|_| fragment.clip.is_none());
    if let Some((shape, advance)) = drawn {
        let room = output.get() * advance;
        items.push(marker_shape(
            shape,
            (x, baseline),
            room,
            font_size,
            fragment.colour,
        )?);
        return Ok(());
    }
    let clip = clip_band(&fragment, anchor_y, output, page_height)?;
    let marks = text_marks(&fragment, anchor_y, x, output, page_height)?;
    items.extend(marks.behind);
    items.push(DisplayItem::Text {
        text: fragment.text,
        x: Length::try_new(x, "mapping x to physical space")?,
        y: Length::try_new(baseline, "flipping to PDF coordinates")?,
        font_size: FontSize::try_new(font_size)?,
        face: fragment.face,
        positioned: fragment.positioned.map(|run| run.scaled(output.get())),

        colour: fragment.colour,

        clip,
        continued: fragment.continued,
    });

    items.extend(marks.over);
    Ok(())
}

const SQUARE_BULLET_EM: f32 = 0.28;

const CIRCLE_BULLET_EM: f32 = 0.32;

const CIRCLE_BULLET_STROKE_EM: f32 = 0.045;

const BULLET_CENTRE_EM: f32 = 0.36;

fn marker_shape(
    shape: crate::contracts::MarkerShape,
    (x, baseline): (f32, f32),
    room: f32,
    font_size: f32,
    colour: crate::contracts::Rgb,
) -> Result<DisplayItem, Error> {
    use crate::contracts::MarkerShape;
    let across = font_size
        * match shape {
            MarkerShape::Square => SQUARE_BULLET_EM,
            MarkerShape::Circle => CIRCLE_BULLET_EM,
        };
    let left = Length::try_new(x + (room - across) / 2.0, "placing a bullet")?;
    let bottom = Length::try_new(
        baseline + BULLET_CENTRE_EM * font_size - across / 2.0,
        "placing a bullet",
    )?;
    let across = Length::try_new(across, "sizing a bullet")?;
    Ok(match shape {
        MarkerShape::Square => DisplayItem::Rect {
            x: left,
            y: bottom,
            width: across,
            height: across,
            colour,
        },
        MarkerShape::Circle => DisplayItem::Ring {
            x: left,
            y: bottom,
            diameter: across,
            stroke: Length::try_new(CIRCLE_BULLET_STROKE_EM * font_size, "sizing a bullet")?,
            colour,
        },
    })
}

struct Marked {
    behind: Vec<DisplayItem>,
    over: Vec<DisplayItem>,
}

fn clip_band(
    fragment: &crate::contracts::PlacedFragment,
    anchor_y: Length,
    output: Scale,
    page_height: f32,
) -> Result<Option<crate::contracts::PdfBand>, Error> {
    let Some(band) = fragment.clip else {
        return Ok(None);
    };
    let top = to_physical(anchor_y, band.top, output);
    let height = scale_extent(band.height, output);
    Ok(Some(crate::contracts::PdfBand {
        y: Length::try_new(
            page_height - top - height,
            "flipping a text clip to PDF coordinates",
        )?,
        height: Length::try_new(height, "scaling a text clip")?,
    }))
}

fn text_marks(
    fragment: &crate::contracts::PlacedFragment,
    anchor_y: Length,
    x: f32,
    output: Scale,
    page_height: f32,
) -> Result<Marked, Error> {
    let Some(rules) = &fragment.rules else {
        return Ok(Marked {
            behind: Vec::new(),
            over: Vec::new(),
        });
    };
    let baseline = to_physical(anchor_y, fragment.y, output);
    let (band_top, band_bottom) =
        fragment
            .clip
            .map_or((f32::NEG_INFINITY, f32::INFINITY), |band| {
                let top = to_physical(anchor_y, band.top, output);
                (top, top + scale_extent(band.height, output))
            });
    let clip = clip_band(fragment, anchor_y, output, page_height)?;

    let rectangle = |strip: crate::contracts::Strip| {
        let top = (baseline + output.get() * strip.below_baseline).max(band_top);
        let bottom =
            (baseline + output.get() * (strip.below_baseline + strip.height)).min(band_bottom);
        (bottom > top).then(|| {
            Ok::<_, Error>(DisplayItem::Rect {
                x: Length::try_new(x + output.get() * strip.offset, "placing a text mark")?,
                y: Length::try_new(page_height - bottom, "flipping a text mark")?,
                width: Length::try_new(output.get() * strip.width, "sizing a text mark")?,
                height: Length::try_new(bottom - top, "sizing a text mark")?,
                colour: strip.colour,
            })
        })
    };

    let wave_item = |wave: crate::contracts::Wave| {
        if wave.wavelength.is_nan() || wave.wavelength <= 0.0 {
            return Some(Err(Error::InvariantBroken {
                context: "a wave's wavelength is not positive",
            }));
        }
        let half = output.get() * (wave.amplitude + wave.thickness) / 2.0;
        let centre = baseline + output.get() * wave.centre;
        let top = (centre - half).max(band_top);
        let bottom = (centre + half).min(band_bottom);
        (bottom > top).then(|| {
            Ok::<_, Error>(DisplayItem::Wave {
                ribbon: crate::contracts::WaveRibbon {
                    x: Length::try_new(x, "placing a wave")?,
                    width: Length::try_new(output.get() * wave.width, "sizing a wave")?,
                    centre: Length::try_new(page_height - centre, "flipping a wave")?,
                    amplitude: Length::try_new(output.get() * wave.amplitude, "sizing a wave")?,
                    wavelength: Length::try_new(output.get() * wave.wavelength, "sizing a wave")?,
                    thickness: Length::try_new(output.get() * wave.thickness, "sizing a wave")?,
                },
                colour: wave.colour,
                clip,
            })
        })
    };
    let size = fragment.font_size.get();
    Ok(Marked {
        behind: rules
            .behind(size)
            .into_iter()
            .filter_map(rectangle)
            .collect::<Result<_, _>>()?,
        over: rules
            .marks(size)
            .filter_map(|mark| match mark {
                crate::contracts::Mark::Band(strip) => rectangle(strip),
                crate::contracts::Mark::Wave(wave) => wave_item(wave),
            })
            .collect::<Result<_, _>>()?,
    })
}

fn rect_item(
    rect: crate::contracts::PlacedRect,
    anchor: (Length, Length),
    layout_left: Length,
    output: Scale,
    page_height: f32,
) -> Result<DisplayItem, Error> {
    let (anchor_x, anchor_y) = anchor;

    let top = to_physical(anchor_y, rect.y, output);
    let height = scale_extent(rect.height, output);
    let bottom = page_height - (top + height);
    Ok(DisplayItem::Rect {
        x: Length::try_new(
            to_physical_across(layout_left, anchor_x, rect.x, output),
            "mapping a rect's x to physical space",
        )?,
        y: Length::try_new(bottom, "flipping a rect to PDF coordinates")?,
        width: Length::try_new(scale_extent(rect.width, output), "scaling a rect's width")?,
        height: Length::try_new(height, "scaling a rect's height")?,
        colour: rect.colour,
    })
}

fn page_anchor(frames: ClassFrames, index: usize) -> (Length, Length) {
    let margin = frames.of_index(index).margin();
    (margin.left, margin.top)
}

fn map_destination(
    destination: FragmentDestination,
    page_size: PageSize,
    layout_left: Length,
    frames: ClassFrames,
    output: Scale,
) -> Result<PdfDestination, Error> {
    let page_height = page_size.height().get();
    let (page, left, top) = match destination {
        FragmentDestination::DocumentTop => (0, 0.0, page_height),
        FragmentDestination::Position(position) => {
            let (target_x, anchor_y) = page_anchor(frames, position.page());
            let left = to_physical_across(layout_left, target_x, position.x(), output);
            let from_top = to_physical(anchor_y, position.y(), output);
            (position.page(), left.max(0.0), page_height - from_top)
        }
    };
    Ok(PdfDestination {
        page,
        left: Length::try_new(left, "a destination's physical left edge")?,
        top: Length::try_new(top.max(0.0), "a destination's physical top edge")?,
    })
}

fn map_links(
    links: Vec<crate::contracts::PlacedLink>,
    page: PageSize,
    layout_left: Length,
    (anchor_x, anchor_y): (Length, Length),
    frames: ClassFrames,
    output: Scale,
    destinations: &FragmentDestinations,
) -> Result<Vec<crate::contracts::PdfLink>, Error> {
    let mut mapped = Vec::new();
    for link in links {
        let target = match link.target {
            LinkTarget::External(uri) => PdfLinkTarget::External(uri),
            LinkTarget::Fragment(id) => match destinations.lookup(id)? {
                Some(destination) => PdfLinkTarget::Destination(map_destination(
                    destination,
                    page,
                    layout_left,
                    frames,
                    output,
                )?),

                None => continue,
            },
        };
        let left = to_physical_across(layout_left, anchor_x, link.x, output);
        let top = to_physical(anchor_y, link.y, output);
        let width = scale_extent(link.width, output);
        let height = scale_extent(link.height, output);
        let right = (left + width).min(page.width().get());
        let left = left.max(0.0);
        let physical_top = page.height().get() - top;
        let upper = physical_top.min(page.height().get());
        let lower = (physical_top - height).max(0.0);
        if right > left && upper > lower {
            mapped.push(crate::contracts::PdfLink {
                target,
                x: Length::try_new(left, "clipping a link's physical left edge")?,
                y: Length::try_new(lower, "clipping a link's physical bottom edge")?,
                width: Length::try_new(right - left, "clipping a link's physical width")?,
                height: Length::try_new(upper - lower, "clipping a link's physical height")?,
            });
        }
    }
    Ok(mapped)
}

fn flip_furniture(
    furniture: Vec<crate::contracts::PlacedFurniture>,
    page_height: f32,
    ordered: &mut Vec<DisplayItem>,
) -> Result<(), Error> {
    for piece in furniture {
        match piece {
            crate::contracts::PlacedFurniture::Text {
                text,
                x,
                baseline,
                font_size,
                face,
                positioned,
                colour,
            } => ordered.push(DisplayItem::Text {
                text,
                x,

                y: Length::try_new(
                    page_height - baseline.get(),
                    "flipping furniture text to PDF coordinates",
                )?,
                font_size,
                face,
                positioned,
                colour,

                clip: None,
                continued: false,
            }),
            crate::contracts::PlacedFurniture::Rule {
                x,
                y,
                width,
                height,
                colour,
            } => ordered.push(DisplayItem::Rect {
                x,

                y: Length::try_new(
                    page_height - (y.get() + height.get()),
                    "flipping a furniture rule to PDF coordinates",
                )?,
                width,
                height,
                colour,
            }),

            crate::contracts::PlacedFurniture::Wave { ribbon, colour } => {
                ordered.push(DisplayItem::Wave {
                    ribbon: crate::contracts::WaveRibbon {
                        centre: Length::try_new(
                            page_height - ribbon.centre.get(),
                            "flipping a furniture wave to PDF coordinates",
                        )?,
                        ..ribbon
                    },
                    colour,
                    clip: None,
                });
            }
        }
    }

    Ok(())
}
