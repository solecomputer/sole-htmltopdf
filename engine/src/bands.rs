use crate::contracts::{
    BandSettings, Error, LinkPolicy, LinkRefusals, RenderHost, Requester, Warning,
    resolve_linked_texts,
};
use crate::{boxes, cascade, parse};

pub(crate) struct PageFurnitures {
    seat: crate::contracts::Furniture,
    first: crate::contracts::Furniture,
    left: crate::contracts::Furniture,
    right: crate::contracts::Furniture,
}

impl PageFurnitures {
    #[must_use]
    pub(crate) fn new(
        page: &crate::contracts::PageFurniture,
        flags: &crate::contracts::Furniture,
    ) -> Self {
        let merged = |mut furniture: crate::contracts::Furniture| {
            crate::css::merge_furniture(&mut furniture, flags.clone());
            furniture
        };
        Self {
            seat: merged(page.unqualified().clone()),
            first: merged(page.for_class(crate::contracts::PageClass::First)),
            left: merged(page.for_class(crate::contracts::PageClass::Left)),
            right: merged(page.for_class(crate::contracts::PageClass::Right)),
        }
    }

    fn is_empty(&self) -> bool {
        self.first.is_empty() && self.left.is_empty() && self.right.is_empty()
    }

    fn seat_band(&self, top: bool) -> Option<&crate::contracts::MarginBand> {
        if top {
            self.seat.top.as_ref()
        } else {
            self.seat.bottom.as_ref()
        }
    }

    fn bands_mut(&mut self, top: bool) -> [&mut Option<crate::contracts::MarginBand>; 3] {
        if top {
            [&mut self.first.top, &mut self.left.top, &mut self.right.top]
        } else {
            [
                &mut self.first.bottom,
                &mut self.left.bottom,
                &mut self.right.bottom,
            ]
        }
    }

    fn dress(
        self,
        intent: &crate::contracts::RenderingIntent,
        warnings: &mut Vec<Warning>,
    ) -> Result<crate::compose::PageDressings, Error> {
        let margin_of = |class: crate::contracts::PageClass| intent.frames.of_class(class).margin();
        Ok(crate::compose::PageDressings::new(
            dress_class(
                self.first,
                margin_of(crate::contracts::PageClass::First),
                intent,
                warnings,
            )?,
            dress_class(
                self.left,
                margin_of(crate::contracts::PageClass::Left),
                intent,
                warnings,
            )?,
            dress_class(
                self.right,
                margin_of(crate::contracts::PageClass::Right),
                intent,
                warnings,
            )?,
        ))
    }
}

fn dress_class(
    mut furniture: crate::contracts::Furniture,
    margin: crate::contracts::Edges,
    intent: &crate::contracts::RenderingIntent,
    warnings: &mut Vec<Warning>,
) -> Result<crate::compose::Dressing, Error> {
    let refuse = |band: &mut Option<crate::contracts::MarginBand>,
                  available: crate::contracts::Length,
                  edge: &'static str,
                  warnings: &mut Vec<Warning>| {
        let Some(present) = band.as_ref() else {
            return;
        };
        if available.get() > 0.0 && present.spacing.get() >= available.get() {
            crate::compose::push_once(
                warnings,
                Warning::FurnitureRefused {
                    edge,
                    needed: present.spacing.get(),
                    available: available.get(),
                },
            );
            *band = None;
        }
    };
    refuse(&mut furniture.top, margin.top, "--header-spacing", warnings);
    refuse(
        &mut furniture.bottom,
        margin.bottom,
        "--footer-spacing",
        warnings,
    );
    let spacing = |band: Option<&crate::contracts::MarginBand>| band.map(|band| band.spacing);
    let frame = crate::contracts::PageFrame::derive(
        intent.physical_page,
        margin,
        spacing(furniture.top.as_ref()),
        spacing(furniture.bottom.as_ref()),
    )?;
    Ok(crate::compose::Dressing { furniture, frame })
}

pub(crate) fn stamp_furniture(
    pages: &mut crate::contracts::Pages,
    furnitures: PageFurnitures,
    subdocuments: &crate::contracts::Subdocuments,
    usable: crate::contracts::UsableHeight,
    intent: &crate::contracts::RenderingIntent,
    templating: &crate::compose::Templating<'_>,
    warnings: &mut Vec<Warning>,
) -> Result<(), Error> {
    if furnitures.is_empty() {
        return Ok(());
    }
    let dressings = furnitures.dress(intent, warnings)?;
    crate::compose::stamp(
        pages,
        &dressings,
        subdocuments,
        usable,
        templating,
        warnings,
    )?;
    Ok(())
}

fn name_undrawable_ink(band: &'static str, ink: &BandInk, warnings: &mut Vec<Warning>) {
    if ink.rounded > 0 {
        warnings.push(crate::contracts::Warning::BorderRadiusNotDrawn { count: ink.rounded });
    }
    for (kind, count) in [
        ("a background", ink.backgrounds),
        ("table geometry", ink.tables),
    ] {
        if count > 0 {
            warnings.push(crate::contracts::Warning::FurnitureInkNotDrawn { band, kind, count });
        }
    }
}

pub(crate) fn refuse_network_bands(settings: &BandSettings<'_>) -> Result<(), Error> {
    for source in [settings.header_html, settings.footer_html]
        .into_iter()
        .flatten()
    {
        if let crate::contracts::BandSource::Path(path) = source {
            let shown = path.display().to_string();
            if ["http://", "https://", "ftp://", "//"]
                .iter()
                .any(|scheme| shown.starts_with(scheme))
            {
                return Err(Error::NetworkInput { origin: shown });
            }
        }
    }
    Ok(())
}

pub(crate) fn read_band_sources(
    settings: &BandSettings<'_>,
    host: &impl RenderHost,
    furnitures: &mut PageFurnitures,
    fonts: &crate::font::FontTable,
    spent: usize,
    warnings: &mut Vec<Warning>,
    link_refusals: &mut LinkRefusals,
) -> crate::contracts::Subdocuments {
    let mut subdocuments = crate::contracts::Subdocuments::default();

    let mut spent = spent;
    for (source, top, named) in [
        (settings.header_html, true, "top"),
        (settings.footer_html, false, "bottom"),
    ] {
        let Some(source) = source else { continue };

        let read = match source {
            crate::contracts::BandSource::Markup(text) => {
                if text.len() > settings.max_input_bytes.saturating_sub(spent) {
                    Err(Error::InputTooLarge {
                        limit: settings.max_input_bytes,
                    })
                } else {
                    Ok(text.clone())
                }
            }
            crate::contracts::BandSource::Path(path) => host
                .read_file(
                    path,
                    settings.max_input_bytes.saturating_sub(spent),
                    Requester::Caller,
                )
                .map_err(Error::Host)
                .and_then(|bytes| {
                    String::from_utf8(bytes).map_err(|error| Error::NotUtf8 {
                        origin: path.display().to_string(),
                        position: error.utf8_error().valid_up_to(),
                    })
                }),
        };
        let markup = match read {
            Ok(markup) => {
                spent = spent.saturating_add(markup.len());
                markup
            }
            Err(error) => {
                warnings.push(crate::contracts::Warning::FurnitureDocumentRefused {
                    band: named,
                    reason: error.to_string(),
                });
                continue;
            }
        };

        let mut band_warnings = Vec::new();

        let compiled = compile_band(
            &markup,
            seed_for(furnitures.seat_band(top)),
            settings,
            host,
            fonts,
            &mut band_warnings,
            link_refusals,
        );
        install_band(
            compiled,
            band_warnings,
            furnitures.bands_mut(top),
            named,
            &mut subdocuments,
            warnings,
        );
    }
    subdocuments
}

struct BandCompiler<'a, 's, H> {
    settings: &'a BandSettings<'s>,
    host: &'a H,
}

#[must_use]
pub(crate) fn band_preparer<'a>(
    settings: &'a BandSettings<'_>,
    host: &'a impl RenderHost,
) -> impl crate::contracts::BandPreparation + 'a {
    BandCompiler { settings, host }
}

impl<H: RenderHost> crate::contracts::BandPreparation for BandCompiler<'_, '_, H> {
    fn compile(
        &self,
        sources: &crate::contracts::LoadedBands<'_>,
        furnitures: &mut PageFurnitures,
        fonts: &crate::font::FontTable,
        work: &mut crate::contracts::BandWork<'_>,
    ) -> crate::contracts::Subdocuments {
        let mut subdocuments = crate::contracts::Subdocuments::default();
        for (markup, top, named) in [
            (sources.top.as_deref(), true, "top"),
            (sources.bottom.as_deref(), false, "bottom"),
        ] {
            let Some(markup) = markup else { continue };
            let mut band_warnings = Vec::new();
            let compiled = self.compile_one(
                markup,
                seed_for(furnitures.seat_band(top)),
                fonts,
                work,
                &mut band_warnings,
            );
            install_band(
                compiled,
                band_warnings,
                furnitures.bands_mut(top),
                named,
                &mut subdocuments,
                work.warnings,
            );
        }
        subdocuments
    }
}

impl<H: RenderHost> BandCompiler<'_, '_, H> {
    fn compile_one(
        &self,
        markup: &str,
        seed: Option<crate::contracts::RootSeed>,
        fonts: &crate::font::FontTable,
        work: &mut crate::contracts::BandWork<'_>,
        warnings: &mut Vec<Warning>,
    ) -> Result<(crate::contracts::BoxTree, BandInk), Error> {
        if work.nodes.remaining() == 0 {
            return Err(Error::DocumentTooComplex {
                limit: "node count",
                seen: 0,
            });
        }
        let (dom, parse_warnings) = parse::parse_budgeted(
            markup.as_bytes().to_vec(),
            "furniture",
            crate::contracts::DocumentBase::None,
            work.nodes,
            self.settings.max_depth,
            self.settings.encoding,
        )?;
        warnings.extend(parse_warnings);
        let linked = crate::contracts::resolve_linked_texts_budgeted(
            &dom,
            self.host,
            self.settings.media,
            warnings,
            work.linked,
        );
        finish_band(
            dom,
            linked,
            seed,
            self.settings,
            fonts,
            warnings,
            work.link_refusals,
        )
    }
}

fn install_band(
    compiled: Result<(crate::contracts::BoxTree, BandInk), Error>,
    band_warnings: Vec<Warning>,
    bands: [&mut Option<crate::contracts::MarginBand>; 3],
    named: &'static str,
    subdocuments: &mut crate::contracts::Subdocuments,
    warnings: &mut Vec<Warning>,
) {
    let compiled = match compiled {
        Ok(compiled) => compiled,
        Err(error) => {
            warnings.extend(band_warnings.into_iter().map(|inner| {
                crate::contracts::Warning::FurnitureDocument {
                    band: named,
                    inner: Box::new(inner),
                }
            }));
            warnings.push(crate::contracts::Warning::FurnitureDocumentRefused {
                band: named,
                reason: error.to_string(),
            });
            return;
        }
    };
    warnings.extend(band_warnings.into_iter().map(|inner| {
        crate::contracts::Warning::FurnitureDocument {
            band: named,
            inner: Box::new(inner),
        }
    }));
    let (compiled, ink) = compiled;
    name_undrawable_ink(named, &ink, warnings);
    let id = subdocuments.add(compiled);

    for band in bands {
        place_document(band, id, named, warnings);
    }
}

fn place_document(
    band: &mut Option<crate::contracts::MarginBand>,
    id: crate::contracts::SubdocumentId,
    named: &'static str,
    warnings: &mut Vec<Warning>,
) {
    match band {
        Some(existing) => {
            let Some(centre) = existing.content.get_mut(1) else {
                return;
            };
            if !centre.is_empty() {
                crate::compose::push_once(
                    warnings,
                    crate::contracts::Warning::FurnitureBoxDisplaced {
                        band: named,
                        box_name: "centre",
                    },
                );
            }
            *centre = crate::contracts::BoxContent::Document(id);
        }
        None => *band = Some(crate::contracts::MarginBand::for_subdocument(id)),
    }
}

fn compile_band(
    markup: &str,
    seed: Option<crate::contracts::RootSeed>,
    settings: &BandSettings<'_>,
    host: &impl RenderHost,
    fonts: &crate::font::FontTable,
    warnings: &mut Vec<Warning>,
    link_refusals: &mut LinkRefusals,
) -> Result<(crate::contracts::BoxTree, BandInk), Error> {
    let (dom, parse_warnings) = parse::parse(
        markup.as_bytes().to_vec(),
        "furniture",
        crate::contracts::DocumentBase::None,
        settings.max_nodes,
        settings.max_depth,
        settings.encoding,
    )?;
    warnings.extend(parse_warnings);
    let medium = settings.media;
    let linked = resolve_linked_texts(&dom, host, medium, warnings);
    finish_band(dom, linked, seed, settings, fonts, warnings, link_refusals)
}

fn finish_band(
    dom: crate::contracts::Dom,
    linked: crate::contracts::LinkedStylesheets,
    seed: Option<crate::contracts::RootSeed>,
    settings: &BandSettings<'_>,
    fonts: &crate::font::FontTable,
    warnings: &mut Vec<Warning>,
    link_refusals: &mut LinkRefusals,
) -> Result<(crate::contracts::BoxTree, BandInk), Error> {
    let medium = settings.media;
    let linked = linked
        .slots
        .into_iter()
        .map(|source| source.map(|source| source.text))
        .collect();
    let (styled, css_warnings, band_link_refusals) = cascade::cascade_in_environment(
        dom,
        linked,
        settings.colours,
        medium,
        LinkPolicy::FurnitureUnavailable,
        crate::contracts::CascadeRules::new(
            settings.column_gaps,
            settings.box_widths,
            settings.presentational_hints,
            settings.modern_sheet,
            settings.table_height,
        ),
        seed,
    )?;
    link_refusals.merge(&band_link_refusals);
    crate::fragments::count_policy_refusals(
        &styled.fragments,
        settings.internal_links,
        link_refusals,
    );
    warnings.extend(css_warnings);
    if !styled.font_faces.is_empty() {
        warnings.push(Warning::FurnitureFontFacesIgnored {
            count: styled.font_faces.len(),
        });
    }
    if !styled.author_page.is_empty() {
        warnings.push(Warning::AuthorPageIgnored {
            reason: "page geometry in a header/footer subdocument cannot establish the body page",
        });
    }

    let mut tree = boxes::build_with_fonts(styled, warnings, Some(fonts))?;

    let mut images = 0_usize;
    strip_band_images(&mut tree.root, &mut images);
    if images > 0 {
        warnings.push(Warning::FurnitureImageNotDrawn { count: images });
    }

    let mut ink = BandInk::default();
    survey_band_ink(&tree.root, &mut ink);
    if tree.canvas.is_some() {
        ink.backgrounds = ink.backgrounds.saturating_add(1);
    }
    Ok((tree, ink))
}

fn seed_for(band: Option<&crate::contracts::MarginBand>) -> Option<crate::contracts::RootSeed> {
    let band = band?;
    Some(crate::contracts::RootSeed {
        font_size: Some(band.font_size),

        font_family: Some(match band.face {
            crate::metrics::Face::Helvetica
            | crate::metrics::Face::HelveticaBold
            | crate::metrics::Face::HelveticaOblique
            | crate::metrics::Face::HelveticaBoldOblique => crate::contracts::FontFamily::Helvetica,
            crate::metrics::Face::Courier
            | crate::metrics::Face::CourierBold
            | crate::metrics::Face::CourierOblique
            | crate::metrics::Face::CourierBoldOblique => crate::contracts::FontFamily::Courier,
            crate::metrics::Face::TimesRoman
            | crate::metrics::Face::TimesBold
            | crate::metrics::Face::TimesItalic
            | crate::metrics::Face::TimesBoldItalic => crate::contracts::FontFamily::Times,
        }),
        colour: Some(band.colour),
    })
}

#[derive(Debug, Default)]
struct BandInk {
    backgrounds: usize,

    rounded: usize,
    tables: usize,
}

fn survey_band_ink(node: &crate::contracts::BoxNode, seen: &mut BandInk) {
    if node.surface != crate::contracts::Surface::Canvas {
        seen.backgrounds = seen.backgrounds.saturating_add(1);
    }

    if node.border.any() && !node.border_radius.is_square() {
        seen.rounded = seen.rounded.saturating_add(1);
    }
    if matches!(
        node.display,
        crate::contracts::Display::Table
            | crate::contracts::Display::Row
            | crate::contracts::Display::RowGroup
            | crate::contracts::Display::Cell
    ) {
        seen.tables = seen.tables.saturating_add(1);
    }
    for child in &node.children {
        survey_band_ink(child, seen);
    }
}

fn strip_band_images(node: &mut crate::contracts::BoxNode, count: &mut usize) {
    if let crate::contracts::InlineContent::Replaced(request) = &node.content {
        *count = count.saturating_add(1);
        node.content = match &request.alt {
            Some(alt) if !alt.is_empty() => crate::contracts::InlineContent::Text(alt.clone()),
            _ => crate::contracts::InlineContent::Empty,
        };
    }
    for child in &mut node.children {
        strip_band_images(child, count);
    }
}
