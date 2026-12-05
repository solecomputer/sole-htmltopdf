use crate::contracts::{
    BandSettings, Error, LinkPolicy, LinkRefusals, RenderHost, Requester, Warning,
    resolve_linked_texts,
};
use crate::{boxes, cascade, parse};

pub(crate) fn stamp_furniture(
    pages: &mut crate::contracts::Pages,
    furniture: &crate::contracts::Furniture,
    subdocuments: &crate::contracts::Subdocuments,
    usable: crate::contracts::UsableHeight,
    intent: &crate::contracts::RenderingIntent,
    templating: &crate::compose::Templating<'_>,
    warnings: &mut Vec<crate::contracts::Warning>,
) -> Result<(), Error> {
    if furniture.is_empty() {
        return Ok(());
    }

    let mut furniture = furniture.clone();
    let refuse = |band: &mut Option<crate::contracts::MarginBand>,
                  available: crate::contracts::Length,
                  edge: &'static str,
                  warnings: &mut Vec<crate::contracts::Warning>| {
        let Some(present) = band.as_ref() else {
            return;
        };
        if available.get() > 0.0 && present.spacing.get() >= available.get() {
            warnings.push(crate::contracts::Warning::FurnitureRefused {
                edge,
                needed: present.spacing.get(),
                available: available.get(),
            });
            *band = None;
        }
    };
    refuse(
        &mut furniture.top,
        intent.layout_margin.top,
        "--header-spacing",
        warnings,
    );
    refuse(
        &mut furniture.bottom,
        intent.layout_margin.bottom,
        "--footer-spacing",
        warnings,
    );
    if furniture.is_empty() {
        return Ok(());
    }

    let spacing = |band: Option<&crate::contracts::MarginBand>| band.map(|band| band.spacing);
    let frame = crate::contracts::PageFrame::derive(
        intent.physical_page,
        intent.layout_margin,
        spacing(furniture.top.as_ref()),
        spacing(furniture.bottom.as_ref()),
    )?;
    crate::compose::stamp(
        pages,
        &furniture,
        subdocuments,
        usable,
        &frame,
        templating,
        warnings,
    )?;

    Ok(())
}

fn name_undrawable_ink(band: &'static str, ink: &BandInk, warnings: &mut Vec<Warning>) {
    for (kind, count) in [
        ("a background", ink.backgrounds),
        ("borders", ink.borders),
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
    furniture: &mut crate::contracts::Furniture,
    fonts: &crate::font::FontTable,
    spent: usize,
    warnings: &mut Vec<Warning>,
    link_refusals: &mut LinkRefusals,
) -> crate::contracts::Subdocuments {
    let mut subdocuments = crate::contracts::Subdocuments::default();

    let mut spent = spent;
    for (source, band, named) in [
        (settings.header_html, &mut furniture.top, "top"),
        (settings.footer_html, &mut furniture.bottom, "bottom"),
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
            seed_for(band.as_ref()),
            settings,
            host,
            fonts,
            &mut band_warnings,
            link_refusals,
        );
        install_band(
            compiled,
            band_warnings,
            band,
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
        furniture: &mut crate::contracts::Furniture,
        fonts: &crate::font::FontTable,
        work: &mut crate::contracts::BandWork<'_>,
    ) -> crate::contracts::Subdocuments {
        let mut subdocuments = crate::contracts::Subdocuments::default();
        for (markup, band, named) in [
            (sources.top.as_deref(), &mut furniture.top, "top"),
            (sources.bottom.as_deref(), &mut furniture.bottom, "bottom"),
        ] {
            let Some(markup) = markup else { continue };
            let mut band_warnings = Vec::new();
            let compiled = self.compile_one(
                markup,
                seed_for(band.as_ref()),
                fonts,
                work,
                &mut band_warnings,
            );
            install_band(
                compiled,
                band_warnings,
                band,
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
    band: &mut Option<crate::contracts::MarginBand>,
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
    match band {
        Some(existing) => {
            let Some(centre) = existing.content.get_mut(1) else {
                return;
            };
            if !centre.is_empty() {
                warnings.push(crate::contracts::Warning::FurnitureBoxDisplaced {
                    band: named,
                    box_name: "centre",
                });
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
        seed,
    )?;
    link_refusals.merge(&band_link_refusals);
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
    borders: usize,
    tables: usize,
}

fn survey_band_ink(node: &crate::contracts::BoxNode, seen: &mut BandInk) {
    if node.surface != crate::contracts::Surface::Canvas {
        seen.backgrounds = seen.backgrounds.saturating_add(1);
    }

    if node.border.any() {
        seen.borders = seen.borders.saturating_add(1);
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
