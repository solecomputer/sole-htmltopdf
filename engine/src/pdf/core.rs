use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str, TextStr};

use crate::contracts::{
    DisplayItem, DisplayList, Error, OutputColours, OutputPolicy, PdfBand, PdfBytes, Warning,
};
use crate::reader_text::{self, Lane, Segment};

use super::bookmarks::{
    MAX_BOOKMARK_ITEMS, OutlineNode, allocate_outline, clamp_bookmarks, write_outline,
};
use super::colour;
use super::contracts::{
    DocumentAssets, DocumentDisplay, DocumentDisplays, DocumentWrite, JoinedWritten, Paint, Written,
};
use super::fonts::{
    EmbeddedFont, EmbeddedNames, FontObjects, MAX_SUBSET_BYTES_PER_DOCUMENT, allocate_fonts,
    run_keys, write_embedded_fonts, write_fonts,
};
use super::images::{
    NamedImage, draw_image, grayscale_image_warning, images_used, write_image_xobject,
};
use super::links::{
    MAX_LINK_ANNOTATIONS, clamp_links, restrict_uri_annotations, write_link_annotation,
};
use super::reader::ReaderFonts;
use super::transparency::{NamedState, states_on_page, states_used, write_states};

#[allow(
    clippy::too_many_arguments,
    reason = "one text item's drawing state; a struct would only rename the list"
)]
fn show_text(
    content: &mut Content,
    segments: &[Segment<'_>],
    reader: &ReaderFonts,
    x: crate::contracts::Length,
    y: crate::contracts::Length,
    font_size: crate::contracts::FontSize,
    face: crate::metrics::Face,
    paint: Paint,
    (letter_spacing, word_spacing): (f32, f32),
) {
    content.save_state();
    colour::fill(content, paint);
    content.begin_text();

    if letter_spacing != 0.0 {
        content.set_char_spacing(letter_spacing);
    }
    if word_spacing != 0.0 {
        content.set_word_spacing(word_spacing);
    }

    if let Some(first) = segments.first().filter(|first| first.lane == Lane::Base)
        && segments.len() == 1
    {
        content.set_font(Name(face.resource_name()), font_size.get());
        content.next_line(x.get(), y.get());
        content.show(Str(&crate::encoding::to_winansi(first.text)));
    } else {
        content.next_line(x.get(), y.get());
        reader.show(content, segments, face, font_size.get());
    }
    content.end_text();
    content.restore_state();
}

fn fill_rect(
    content: &mut Content,
    x: crate::contracts::Length,
    y: crate::contracts::Length,
    width: crate::contracts::Length,
    height: crate::contracts::Length,
    paint: Paint,
) {
    content.save_state();
    colour::fill(content, paint);
    content.rect(x.get(), y.get(), width.get(), height.get());
    content.fill_nonzero();
    content.restore_state();
}

fn show_authored_text(
    content: &mut Content,
    run: &crate::font::PositionedRun,
    font: &EmbeddedFont,
    x: crate::contracts::Length,
    y: crate::contracts::Length,
    font_size: crate::contracts::FontSize,
    paint: Paint,
) {
    content.save_state();
    colour::fill(content, paint);
    content.begin_text();
    content.set_font(Name(font.resource()), font_size.get());
    let keys = run_keys(run);
    let mut advance = 0.0_f32;
    for (glyph, key) in run.glyphs.iter().zip(keys) {
        let Some(cid) = font.cid(&key) else {
            continue;
        };
        content.set_text_matrix([
            1.0,
            0.0,
            0.0,
            1.0,
            x.get() + advance + glyph.x_offset,
            y.get() + glyph.y_offset,
        ]);
        let shown = cid.to_be_bytes();
        let mut positioned = content.show_positioned();
        let mut items = positioned.items();
        items.show(Str(&shown));

        items.adjust(-glyph.x_advance * 1_000.0 / font_size.get());
        items.finish();
        positioned.finish();
        advance += glyph.x_advance;
    }
    content.end_text();
    content.restore_state();
}

struct PageObject {
    page_id: Ref,
    content_id: Ref,
    tree_id: Ref,
    size: (f32, f32),
    annotations: Vec<Ref>,
    shadings: std::collections::BTreeMap<Vec<u8>, Ref>,
}

fn write_page_object(
    pdf: &mut Pdf,
    ids: PageObject,
    font_objects: &FontObjects,
    on_this_page: &[&NamedImage],
    states: &[&NamedState],
) {
    let (width, height) = ids.size;
    let mut page_object = pdf.page(ids.page_id);
    page_object
        .parent(ids.tree_id)
        .media_box(Rect::new(0.0, 0.0, width, height))
        .contents(ids.content_id);
    if !ids.annotations.is_empty() {
        page_object.annotations(ids.annotations);
    }
    let mut resources = page_object.resources();
    let mut fonts = resources.fonts();
    for (face, font_id) in font_objects.base() {
        fonts.pair(Name(face.resource_name()), *font_id);
    }
    for font in font_objects.embedded() {
        fonts.pair(Name(font.resource()), font.type0());
    }
    for (resource, id) in font_objects.reader().resources() {
        fonts.pair(Name(&resource), id);
    }
    fonts.finish();
    if !ids.shadings.is_empty() {
        let mut shadings = resources.shadings();
        for (name, id) in ids.shadings {
            shadings.pair(Name(&name), id);
        }
    }

    if !on_this_page.is_empty() {
        let mut xobjects = resources.x_objects();
        for (_, id, name, _) in on_this_page {
            xobjects.pair(Name(name), *id);
        }
        xobjects.finish();
    }

    if !states.is_empty() {
        let mut graphics = resources.ext_g_states();
        for (_, id, name) in states {
            graphics.pair(Name(name), *id);
        }
        graphics.finish();
    }
    resources.finish();
    page_object.finish();
}

fn finish_warnings(
    omitted_links: usize,
    omitted_bookmarks: usize,
    undrawable: usize,
    unembedded_fonts: usize,
    unrepresentable: usize,
    first_unrepresentable: Option<char>,
) -> Vec<Warning> {
    let mut warnings = Vec::new();
    if omitted_links > 0 {
        warnings.push(Warning::LinkAnnotationsOmitted {
            count: omitted_links,
            limit: MAX_LINK_ANNOTATIONS,
        });
    }
    if omitted_bookmarks > 0 {
        warnings.push(Warning::BookmarksOmitted {
            count: omitted_bookmarks,
            limit: MAX_BOOKMARK_ITEMS,
        });
    }

    if undrawable > 0 {
        warnings.push(Warning::ImageSkipped {
            count: undrawable,
            cause: "its asset was not in the document's table when the page was written",
        });
    }
    if unembedded_fonts > 0 {
        warnings.push(Warning::AuthoredFontsNotEmbedded {
            count: unembedded_fonts,
        });
    }
    if let Some(first) = first_unrepresentable {
        warnings.push(Warning::UnrepresentableCharacters {
            count: unrepresentable,
            first,
        });
    }
    warnings
}

struct Ink {
    content: Content,

    unrepresentable: usize,
    first_unrepresentable: Option<char>,

    undrawable: usize,
}

fn clipped_to(sheet: (f32, f32)) -> Content {
    let mut content = Content::new();
    content.save_state();
    content.rect(0.0, 0.0, sheet.0, sheet.1);
    content.clip_nonzero();
    content.end_path();
    content
}

fn note_unshown(
    style: crate::contracts::FallbackStyle,
    reader: &ReaderFonts,
    (count, first): &mut (usize, Option<char>),
    segments: &[Segment<'_>],
) {
    for segment in segments.iter().filter(|s| s.lane != Lane::Base) {
        for character in segment
            .text
            .chars()
            .filter(|c| reader.embedded_code(style, *c).is_none())
        {
            *count = count.saturating_add(1);
            first.get_or_insert(character);
        }
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "one ordered match over every painted item, so the painter's order stays in one place"
)]
fn page_content(
    items: Vec<DisplayItem>,
    on_this_page: &[&NamedImage],
    states: &[&NamedState],
    font_objects: &FontObjects,
    sheet: (f32, f32),
    output_colours: OutputColours,
) -> Ink {
    let mut lacking = (0_usize, None::<char>);
    let mut undrawable = 0_usize;

    let mut content = clipped_to(sheet);

    for item in items {
        match item {
            DisplayItem::Text {
                text,
                x,
                y,
                font_size,
                face,
                colour,
                clip,
                continued,
                positioned,
                letter_spacing,
                word_spacing,
            } => {
                if let Some(band) = clip {
                    clip_to_band(&mut content, band, sheet);
                }
                if continued {
                    begin_actual_text_span(&mut content);
                }
                let paint = colour::select(colour, output_colours);
                if let Some(run) = positioned.as_ref()
                    && let Some(font) = font_objects
                        .embedded()
                        .iter()
                        .find(|font| font.face() == run.face)
                {
                    show_authored_text(&mut content, run, font, x, y, font_size, paint);
                } else {
                    let segments = reader_text::segments(&text);

                    if !continued {
                        note_unshown(face.into(), font_objects.reader(), &mut lacking, &segments);
                    }
                    show_text(
                        &mut content,
                        &segments,
                        font_objects.reader(),
                        x,
                        y,
                        font_size,
                        face,
                        paint,
                        (letter_spacing, word_spacing),
                    );
                }
                if continued {
                    content.end_marked_content();
                }
                if clip.is_some() {
                    content.restore_state();
                }
            }
            DisplayItem::Rect {
                x,
                y,
                width,
                height,
                colour,
            } => {
                let paint = colour::select(colour, output_colours);
                fill_rect(&mut content, x, y, width, height, paint);
            }
            DisplayItem::RadialFill {
                outline,
                centre,
                radii,
                start,
                end,
            } => {
                content.save_state();
                super::rounded::path(&mut content, &outline);
                content.clip_nonzero();
                content.end_path();
                content.transform([
                    radii.0.get(),
                    0.0,
                    0.0,
                    radii.1.get(),
                    centre.0.get(),
                    centre.1.get(),
                ]);
                content.shading(Name(&colour::shading_name(start, end)));
                content.restore_state();
            }
            DisplayItem::RoundedFill { outline, colour } => {
                let paint = colour::select(colour, output_colours);
                super::rounded::fill(&mut content, &outline, paint);
            }
            DisplayItem::Shadow {
                hole,
                layers,
                colour,
            } => {
                let paint = colour::select(colour, output_colours);

                let _ = super::rounded::fill_shadow(&mut content, &hole, &layers, paint, states);
            }
            DisplayItem::RoundedRing {
                outer,
                inner,
                colour,
            } => {
                let paint = colour::select(colour, output_colours);
                super::rounded::fill_ring(&mut content, &outer, &inner, paint);
            }
            DisplayItem::Ring {
                x,
                y,
                diameter,
                stroke,
                colour,
            } => {
                let paint = colour::select(colour, output_colours);
                super::ring::fill(&mut content, (x, y), diameter, stroke, paint);
            }
            DisplayItem::Wave {
                ribbon,
                colour,
                clip,
            } => super::wave::fill(&mut content, ribbon, clip, colour, output_colours),
            DisplayItem::Vector {
                graphic,
                x,
                y,
                width,
                height,
                opacity,
            } => match super::transparency::open(&mut content, opacity, states) {
                Some(opened) => {
                    super::vector::fill(
                        &mut content,
                        &graphic,
                        x,
                        y,
                        width,
                        height,
                        output_colours,
                    );
                    if opened {
                        content.restore_state();
                    }
                }
                None => undrawable = undrawable.saturating_add(1),
            },
            DisplayItem::Image {
                asset,
                x,
                y,
                width,
                height,
                opacity,
            } => match on_this_page.iter().find(|(id, ..)| *id == asset) {
                Some((_, _, name, orientation)) => {
                    match super::transparency::open(&mut content, opacity, states) {
                        Some(opened) => {
                            draw_image(&mut content, Name(name), x, y, width, height, *orientation);
                            if opened {
                                content.restore_state();
                            }
                        }
                        None => undrawable = undrawable.saturating_add(1),
                    }
                }
                None => undrawable = undrawable.saturating_add(1),
            },
        }
    }

    content.restore_state();

    Ink {
        content,
        unrepresentable: lacking.0,
        first_unrepresentable: lacking.1,
        undrawable,
    }
}

fn clip_to_band(content: &mut Content, band: PdfBand, sheet: (f32, f32)) {
    content.save_state();
    content.rect(0.0, band.y.get(), sheet.0, band.height.get());
    content.clip_nonzero();
    content.end_path();
}

fn begin_actual_text_span(content: &mut Content) {
    content
        .begin_marked_content_with_properties(Name(b"Span"))
        .properties()
        .actual_text(TextStr(""));
}

fn write_document_info(pdf: &mut Pdf, id: Ref, title: Option<&str>) {
    let mut info = pdf.document_info(id);
    info.producer(TextStr("sole-htmltopdf"));

    if let Some(title) = title {
        info.title(TextStr(title));
    }
    info.finish();
}

pub(crate) fn write(
    list: DisplayList,
    title: Option<&str>,
    assets: &crate::contracts::Assets,
    output_policy: OutputPolicy,
) -> Result<Written, Error> {
    let written = write_documents(
        DocumentDisplays {
            first: DocumentDisplay {
                occurrence: std::num::NonZeroUsize::MIN,
                list,
                assets: DocumentAssets::Borrowed(assets),
            },
            rest: Vec::new(),
        },
        title,
        output_policy,
    );
    let written = written?;
    Ok(Written {
        pdf: written.pdf,
        warnings: written
            .documents
            .into_iter()
            .flat_map(|document| {
                debug_assert_eq!(
                    document.occurrence,
                    std::num::NonZeroUsize::MIN,
                    "the single-stream wrapper supplied exactly one occurrence"
                );
                document.warnings
            })
            .collect(),
    })
}

struct PreparedPacket<'a> {
    packet: DocumentDisplay<'a>,
    fonts: FontObjects,
    image_ids: Vec<NamedImage>,

    mask_ids: Vec<(usize, Ref)>,

    states: Vec<NamedState>,
    omitted_links: usize,
    omitted_bookmarks: usize,
    grayscale_notice: Option<Warning>,
}

struct AllocatedPacket<'a> {
    prepared: PreparedPacket<'a>,
    pages: Vec<(Ref, Ref, Vec<Ref>)>,

    outline: Vec<OutlineNode>,
}

#[must_use]
fn prepare_packet<'a>(
    mut packet: DocumentDisplay<'a>,
    alloc: &mut Ref,
    links: &mut crate::contracts::Allowance<crate::contracts::PdfLinks>,
    bookmarks: &mut crate::contracts::Allowance<crate::contracts::PdfBookmarks>,
    subsets: &mut crate::contracts::Allowance<crate::contracts::SubsetBytes>,
    names: &mut EmbeddedNames,
    output_policy: OutputPolicy,
) -> PreparedPacket<'a> {
    restrict_uri_annotations(&mut packet.list, output_policy.external_links);
    let omitted_links = clamp_links(&mut packet.list, links);
    let (kept_bookmarks, omitted_bookmarks) =
        clamp_bookmarks(std::mem::take(&mut packet.list.bookmarks), bookmarks);
    packet.list.bookmarks = kept_bookmarks;
    let fonts = allocate_fonts(
        &packet.list,
        &packet.assets.as_assets().fonts,
        alloc,
        subsets,
        names,
    );

    let drawn = images_used(&packet.list);
    let grayscale_notice =
        grayscale_image_warning(&drawn, packet.assets.as_assets(), output_policy.colours);
    let image_ids: Vec<NamedImage> = drawn
        .iter()
        .enumerate()
        .map(|(position, asset)| {
            let orientation = packet
                .assets
                .as_assets()
                .get(crate::contracts::AssetId::from_index(*asset))
                .map_or(
                    crate::image::Orientation::Upright,
                    crate::image::Embeddable::orientation,
                );
            let name = format!("Im{position}").into_bytes();
            (*asset, alloc.bump(), name, orientation)
        })
        .collect();
    let mask_ids = drawn
        .iter()
        .filter(|asset| {
            packet
                .assets
                .as_assets()
                .get(crate::contracts::AssetId::from_index(**asset))
                .is_some_and(|image| image.alpha().is_some())
        })
        .map(|asset| (*asset, alloc.bump()))
        .collect();
    let states: Vec<NamedState> = states_used(&packet.list, packet.assets.as_assets())
        .into_iter()
        .enumerate()
        .map(|(position, opacity)| (opacity, alloc.bump(), format!("Gs{position}").into_bytes()))
        .collect();
    PreparedPacket {
        packet,
        fonts,
        image_ids,
        mask_ids,
        states,
        omitted_links,
        omitted_bookmarks,
        grayscale_notice,
    }
}

#[must_use = "the allocated packet must be written, or its error reported"]
fn allocate_packet<'a>(
    mut prepared: PreparedPacket<'a>,
    alloc: &mut Ref,
) -> Result<AllocatedPacket<'a>, Error> {
    let pages: Vec<(Ref, Ref, Vec<Ref>)> = prepared
        .packet
        .list
        .pages
        .iter()
        .map(|page| {
            let page_id = alloc.bump();
            let content_id = alloc.bump();
            let annotations = page.links.iter().map(|_| alloc.bump()).collect();
            (page_id, content_id, annotations)
        })
        .collect();

    let page_refs: Vec<Ref> = pages.iter().map(|(page_id, _, _)| *page_id).collect();
    let tree = std::mem::take(&mut prepared.packet.list.bookmarks);
    let outline = allocate_outline(tree, &page_refs, alloc)?;
    Ok(AllocatedPacket {
        prepared,
        pages,
        outline,
    })
}

fn page_images<'a>(
    image_ids: &'a [NamedImage],
    items: &[DisplayItem],
    assets: &crate::contracts::Assets,
) -> Vec<&'a NamedImage> {
    image_ids
        .iter()
        .filter(|(asset, ..)| {
            items.iter().any(
                |item| matches!(item, DisplayItem::Image { asset: drawn, .. } if drawn == asset),
            )
        })
        .filter(|(asset, ..)| {
            assets
                .get(crate::contracts::AssetId::from_index(*asset))
                .is_some()
        })
        .collect()
}

fn emit_packet(
    pdf: &mut Pdf,
    alloc: &mut Ref,
    allocated: AllocatedPacket<'_>,
    tree_id: Ref,
    output_colours: OutputColours,
) -> Result<DocumentWrite, Error> {
    let AllocatedPacket {
        prepared,
        pages: page_ids,
        ..
    } = allocated;
    let PreparedPacket {
        packet,
        fonts,
        image_ids,
        mask_ids,
        states,
        omitted_links,
        omitted_bookmarks,
        grayscale_notice,
    } = prepared;
    let DocumentDisplay {
        occurrence,
        list,
        assets,
    } = packet;
    let assets = assets.as_assets();
    write_fonts(pdf, fonts.base());
    write_embedded_fonts(pdf, fonts.embedded());
    fonts.reader().write(pdf);
    for (asset, id, ..) in &image_ids {
        if let Some(image) = assets.get(crate::contracts::AssetId::from_index(*asset)) {
            let mask = mask_ids
                .iter()
                .find(|(masked, _)| masked == asset)
                .map(|(_, mask)| *mask);
            write_image_xobject(pdf, *id, mask, image);
        }
    }
    write_states(pdf, &states);
    let mut undrawable = 0_usize;

    let width = list.page_size.width().get();
    let height = list.page_size.height().get();

    let mut unrepresentable = 0_usize;
    let mut first_unrepresentable: Option<char> = None;

    let page_refs: Vec<Ref> = page_ids.iter().map(|(page_id, _, _)| *page_id).collect();
    for (page, (page_id, content_id, annotation_ids)) in list.pages.into_iter().zip(page_ids) {
        let on_this_page = page_images(&image_ids, &page.items, assets);
        let states_here = states_on_page(&states, &page.items, assets);

        let shadings = colour::shadings(pdf, alloc, &page.items, output_colours);
        write_page_object(
            pdf,
            PageObject {
                page_id,
                content_id,
                tree_id,
                size: (width, height),

                annotations: annotation_ids.clone(),
                shadings,
            },
            &fonts,
            &on_this_page,
            &states_here,
        );

        for (link, annotation_id) in page.links.iter().zip(annotation_ids) {
            write_link_annotation(pdf, annotation_id, link, &page_refs)?;
        }

        let ink = page_content(
            page.items,
            &on_this_page,
            &states_here,
            &fonts,
            (width, height),
            output_colours,
        );
        unrepresentable = unrepresentable.saturating_add(ink.unrepresentable);
        if first_unrepresentable.is_none() {
            first_unrepresentable = ink.first_unrepresentable;
        }
        undrawable = undrawable.saturating_add(ink.undrawable);
        let content = ink.content;
        pdf.stream(content_id, &content.finish());
    }

    let mut warnings = finish_warnings(
        omitted_links,
        omitted_bookmarks,
        undrawable,
        fonts.unembedded(),
        unrepresentable,
        first_unrepresentable,
    );

    warnings.extend(grayscale_notice);

    Ok(DocumentWrite {
        occurrence,
        warnings,
    })
}

pub(crate) fn write_documents(
    documents: DocumentDisplays<'_>,
    title: Option<&str>,
    output_policy: OutputPolicy,
) -> Result<JoinedWritten, Error> {
    let mut names = if documents.rest.is_empty() {
        EmbeddedNames::Singleton
    } else {
        EmbeddedNames::Compound { next: 0 }
    };
    let mut links =
        crate::contracts::Allowance::<crate::contracts::PdfLinks>::new(MAX_LINK_ANNOTATIONS);
    let mut bookmarks =
        crate::contracts::Allowance::<crate::contracts::PdfBookmarks>::new(MAX_BOOKMARK_ITEMS);
    let mut subsets = crate::contracts::Allowance::<crate::contracts::SubsetBytes>::new(
        MAX_SUBSET_BYTES_PER_DOCUMENT,
    );
    let mut alloc = Ref::new(1);
    let catalog_id = alloc.bump();
    let tree_id = alloc.bump();
    let prepared: Vec<_> = std::iter::once(documents.first)
        .chain(documents.rest)
        .map(|packet| {
            prepare_packet(
                packet,
                &mut alloc,
                &mut links,
                &mut bookmarks,
                &mut subsets,
                &mut names,
                output_policy,
            )
        })
        .collect();
    let info_id = alloc.bump();
    let mut allocated: Vec<AllocatedPacket<'_>> = prepared
        .into_iter()
        .map(|packet| allocate_packet(packet, &mut alloc))
        .collect::<Result<_, Error>>()?;

    let outline_roots: Vec<OutlineNode> = allocated
        .iter_mut()
        .flat_map(|packet| std::mem::take(&mut packet.outline))
        .collect();
    let outline_id = (!outline_roots.is_empty()).then(|| alloc.bump());
    let mut pdf = Pdf::new();
    {
        let mut catalog = pdf.catalog(catalog_id);
        catalog.pages(tree_id);
        if let Some(outline) = outline_id {
            catalog.outlines(outline);
        }
    }
    let mut tree = pdf.pages(tree_id);
    tree.kids(
        allocated
            .iter()
            .flat_map(|packet| packet.pages.iter().map(|(page, _, _)| *page)),
    );
    tree.count(page_count(
        allocated
            .iter()
            .map(|packet| packet.pages.len())
            .fold(0, usize::saturating_add),
    ));
    tree.finish();
    let documents = allocated
        .into_iter()
        .map(|packet| emit_packet(&mut pdf, &mut alloc, packet, tree_id, output_policy.colours))
        .collect::<Result<Vec<_>, Error>>()?;
    if let Some(outline) = outline_id {
        write_outline(&mut pdf, outline, &outline_roots)?;
    }
    write_document_info(&mut pdf, info_id, title);
    Ok(JoinedWritten {
        pdf: PdfBytes::new(pdf.finish()),
        documents,
    })
}

fn page_count(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}
