use crate::contracts::{
    AcquiredBody, BandSettings, BodyPreparation, DocumentJob, Error, InputRef, LinkPolicy,
    LinkRefusals, OutputPolicy, RenderHost, RenderOptions, RenderOutcome, Warning, assemble,
    read_band_sources, refuse_network_bands, resolve_linked_texts, stamp_furniture,
};
use crate::{boxes, cascade, display, intent, layout, paginate, parse, pdf};

#[allow(
    clippy::too_many_lines,
    reason = "the public pipeline keeps stage ordering and resolved mode decisions visible at one entrance"
)]
pub fn render(
    inputs: &[InputRef],

    mut options: RenderOptions,
    host: &impl RenderHost,
) -> Result<RenderOutcome, Error> {
    if inputs.is_empty() {
        return Err(Error::NoInput);
    }

    let mut warnings: Vec<Warning> = Vec::new();
    let AcquiredBody { bytes, origin } =
        assemble(inputs, host, options.max_input_bytes, &mut warnings)?;

    let author_inputs = std::mem::take(&mut options.author_stylesheets);
    let user_input = options.user_stylesheet.take();
    let prepared = crate::inputs::prepare(
        inputs,
        &options,
        host,
        bytes.len(),
        author_inputs,
        user_input,
    )?;
    let base = prepared.base;

    let image_base = image_base(&base);

    let (dom, parse_warnings) = parse::parse(
        bytes,
        &origin,
        base,
        options.max_nodes,
        options.max_depth,
        options.encoding,
    )?;
    warnings.extend(parse_warnings);

    let (medium, ignored_dpi) = evaluated_media(&options);
    warnings.extend(ignored_dpi);
    let (styled, mut link_refusals) =
        cascade_body(dom, host, &options, medium, prepared.sheets, &mut warnings)?;
    let crate::contracts::PreparedLayout {
        fragments,
        intent,
        mut furniture,
        assets,
    } = body_preparer(&options).prepare(
        styled,
        image_base.as_deref(),
        host,
        crate::contracts::BodyResources::Isolated,
        &mut warnings,
    )?;

    crate::css::merge_furniture(&mut furniture, options.furniture.clone());

    let band_settings = BandSettings {
        max_input_bytes: options.max_input_bytes,
        max_nodes: options.max_nodes,
        max_depth: options.max_depth,
        encoding: options.encoding,
        colours: options.colours,
        header_html: options.header_html.as_ref(),
        footer_html: options.footer_html.as_ref(),
        media: medium.unzoomed(),
    };
    refuse_network_bands(&band_settings)?;
    let subdocuments = read_band_sources(
        &band_settings,
        host,
        &mut furniture,
        &assets.fonts,
        prepared.caller_bytes,
        &mut warnings,
        &mut link_refusals,
    );

    let document_facts = document_facts(&options);

    let mut pages = paginate::paginate(
        fragments,
        intent.layout_page,
        intent.layout_margin,
        intent.usable_height,
        &mut warnings,
    )?;

    let completed = crate::contracts::CompletedRanges::try_from_pages(std::iter::once(&pages))
        .ok_or(Error::InvalidPageSpan)?;
    let span = completed.get(0).ok_or(Error::InvalidPageSpan)?;

    stamp_furniture(
        &mut pages,
        &furniture,
        &subdocuments,
        intent.usable_height,
        &intent,
        &crate::compose::Templating {
            document: &document_facts,
            bindings: &options.furniture_bindings,
            span,
            notices: crate::contracts::TemplateNotices::Primary,
        },
        &mut warnings,
    )?;

    let output_policy = OutputPolicy::from_options(&options);

    let title = options.title;
    finish_pages(
        pages,
        &intent,
        title.as_deref(),
        &assets,
        warnings,
        link_refusals,
        output_policy,
    )
}

#[must_use = "complete-document rendering errors must be handled"]
pub fn render_documents(
    inputs: &[InputRef],
    mut options: RenderOptions,
    host: &impl RenderHost,
) -> Result<RenderOutcome, Error> {
    if inputs.is_empty() {
        return Err(Error::NoInput);
    }
    let sheets = crate::contracts::CallerStylesheets {
        author: std::mem::take(&mut options.author_stylesheets),
        user: options.user_stylesheet.take(),
    };
    let (medium, ignored_dpi) = evaluated_media(&options);
    let decisions = crate::contracts::JobDecisions {
        medium,
        facts: document_facts(&options),
        warnings: ignored_dpi.into_iter().collect(),
    };
    let body = body_preparer(&options);
    crate::contracts::document_job(&options, host, &body, decisions).render(inputs, sheets)
}

#[must_use = "render finalization errors must be handled"]
fn finish_pages(
    pages: crate::contracts::Pages,
    intent: &crate::contracts::RenderingIntent,
    title: Option<&str>,
    assets: &crate::contracts::Assets,
    warnings: Vec<Warning>,
    link_refusals: LinkRefusals,
    output_policy: OutputPolicy,
) -> Result<RenderOutcome, Error> {
    let display_list = display::build(
        pages,
        intent.physical_page,
        intent.layout_margin,
        intent.output,
    )?;
    Ok(finish(
        display_list,
        title,
        assets,
        warnings,
        link_refusals,
        output_policy,
    ))
}

fn acquire_fonts(
    font_faces: Vec<crate::font::FaceRequest>,
    host: &impl RenderHost,
    allowance: Option<&mut crate::contracts::FontAllowance>,
    warnings: &mut Vec<Warning>,
) -> crate::contracts::Assets {
    let mut assets = crate::contracts::Assets::default();

    assets.set_fonts(match allowance {
        Some(allowance) => {
            crate::font::FontTable::acquire_budgeted(font_faces, host, warnings, allowance)
        }
        None => crate::font::FontTable::acquire(font_faces, host, warnings),
    });
    assets
}

fn resolve_page_intent(
    options: &RenderOptions,
    author_page: crate::contracts::AuthorPage,
    warnings: &mut Vec<Warning>,
) -> Result<crate::contracts::RenderingIntent, Error> {
    let baseline = options.baseline_page_geometry();
    let author_requested = author_page.has_refusable_geometry();
    let (selected, author_contributed) = options.authored_page_geometry(author_page);
    let selected = if matches!(options.mode, crate::contracts::RenderMode::Modern) {
        selected
    } else {
        if author_requested {
            warnings.push(Warning::AuthorPageIgnored {
                reason: "the --quirks profile keeps caller page geometry",
            });
        }
        baseline
    };
    match intent::resolve(options, selected.size, selected.margin) {
        Ok(intent) => Ok(intent),
        Err(Error::PageMarginsExceedPage { .. }) if author_contributed => {
            warnings.push(Warning::AuthorPageIgnored {
                reason: "the authored size and margins leave no usable content area; caller/default geometry was used",
            });
            intent::resolve(options, baseline.size, baseline.margin)
        }
        Err(error) => Err(error),
    }
}

#[must_use]
pub(crate) fn body_preparer(
    options: &RenderOptions,
) -> impl crate::contracts::BodyPreparation + '_ {
    BodyCompiler { options }
}

struct BodyCompiler<'a> {
    options: &'a RenderOptions,
}

impl crate::contracts::BodyPreparation for BodyCompiler<'_> {
    fn prepare(
        &self,
        mut styled: crate::contracts::StyledTree,
        image_base: Option<&std::path::Path>,
        host: &impl RenderHost,
        resources: crate::contracts::BodyResources<'_>,
        warnings: &mut Vec<Warning>,
    ) -> Result<crate::contracts::PreparedLayout, Error> {
        let options = self.options;

        let font_faces = std::mem::take(&mut styled.font_faces);
        let (font_allowance, mut image_allowance) = match resources {
            crate::contracts::BodyResources::Isolated => (None, None),
            crate::contracts::BodyResources::Shared { fonts, images } => {
                (Some(fonts), Some(images))
            }
        };
        let mut assets = acquire_fonts(font_faces, host, font_allowance, warnings);
        if let Some(images) = image_allowance.as_deref_mut() {
            assets.images = std::mem::take(images);
        }
        let (css_furniture, author_page, mut box_tree) =
            build_boxes(styled, &assets.fonts, warnings)?;

        let intent = resolve_page_intent(options, author_page, warnings)?;

        let world = crate::contracts::World {
            host,
            base: image_base,
            images: options.images,

            container: intent.usable_width.extent(),
            usable: intent.usable_height.get(),
        };
        acquire_images(&mut box_tree, &world, &mut assets, warnings);
        if let Some(images) = image_allowance {
            *images = std::mem::take(&mut assets.images);
        }

        let fragments = layout::flow(
            box_tree,
            intent.usable_width,
            crate::contracts::UsableWidth::span(
                intent.layout_margin.left.get() * (1.0 - 1.0 / intent.output.get()),
                intent.physical_page.width().get() / intent.output.get(),
            )?,
            intent.usable_height,
        )?;
        warn_about_the_inline_axis(&fragments, &intent, warnings);
        Ok(crate::contracts::PreparedLayout {
            fragments,
            intent,
            furniture: css_furniture,
            assets,
        })
    }
}

#[must_use]
fn finish(
    display_list: crate::contracts::DisplayList,

    title: Option<&str>,
    assets: &crate::contracts::Assets,
    mut warnings: Vec<Warning>,
    link_refusals: LinkRefusals,
    output_policy: OutputPolicy,
) -> RenderOutcome {
    let written: pdf::Written = pdf::write(display_list, title, assets, output_policy);
    warnings.extend(written.warnings);
    warnings.extend(assets.fonts.shaping_warnings());
    if let Some(warning) = link_refusals.into_warning() {
        warnings.push(warning);
    }
    RenderOutcome {
        pdf: written.pdf,
        warnings,
    }
}

fn image_base(base: &crate::contracts::DocumentBase) -> Option<std::path::PathBuf> {
    match base {
        crate::contracts::DocumentBase::Directory(directory) => Some(directory.clone()),
        crate::contracts::DocumentBase::None => None,
    }
}

fn cascade_body(
    dom: crate::contracts::Dom,
    host: &impl RenderHost,
    options: &RenderOptions,
    medium: crate::contracts::MediaEnvironment,
    sheets: crate::contracts::SuppliedStylesheets,
    warnings: &mut Vec<Warning>,
) -> Result<(crate::contracts::StyledTree, LinkRefusals), Error> {
    let linked_texts = resolve_linked_texts(&dom, host, medium, warnings);
    let (styled, css_warnings, link_refusals) = cascade::cascade_with_supplied_sheets(
        dom,
        linked_texts.slots,
        options.colours,
        medium,
        LinkPolicy::External,
        None,
        sheets,
    )?;
    warnings.extend(css_warnings);
    Ok((styled, link_refusals))
}

fn build_boxes(
    mut styled: crate::contracts::StyledTree,
    fonts: &crate::font::FontTable,
    warnings: &mut Vec<Warning>,
) -> Result<
    (
        crate::contracts::Furniture,
        crate::contracts::AuthorPage,
        crate::contracts::BoxTree,
    ),
    Error,
> {
    let furniture = std::mem::take(&mut styled.furniture);
    let author_page = styled.author_page;
    Ok((
        furniture,
        author_page,
        boxes::build_with_fonts(styled, warnings, Some(fonts))?,
    ))
}

fn evaluated_media(
    options: &RenderOptions,
) -> (crate::contracts::MediaEnvironment, Option<Warning>) {
    use crate::contracts::{MediaEnvironment, MediaResolution, RenderMode};
    let medium = evaluated_medium(options.medium, &options.mode);
    let (resolution, warning) = match &options.mode {
        RenderMode::Modern => (
            match options.device_dpi {
                Some(dpi) => MediaResolution::Device {
                    dpi,
                    zoom: options.zoom,
                },
                None => MediaResolution::NativeInfinite,
            },
            None,
        ),
        RenderMode::Wkhtmltopdf0126(_) => (
            MediaResolution::Unsupported,
            options
                .device_dpi
                .map(|_dpi| Warning::DeviceResolutionIgnoredInLegacy),
        ),
    };
    (MediaEnvironment { medium, resolution }, warning)
}

fn evaluated_medium(
    medium: crate::contracts::Medium,
    mode: &crate::contracts::RenderMode,
) -> crate::contracts::Evaluated {
    use crate::contracts::{Evaluated, Medium, RenderMode};
    match medium {
        Medium::Print => Evaluated::Print,
        Medium::Screen => Evaluated::Screen,
        Medium::Default => match mode {
            RenderMode::Modern => Evaluated::Print,
            RenderMode::Wkhtmltopdf0126(_) => Evaluated::Screen,
        },
    }
}

fn report_skipped_images(
    skipped: &[crate::contracts::Skipped],
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    use crate::contracts::Skipped;
    let count = |wanted: Skipped| skipped.iter().filter(|cause| **cause == wanted).count();

    let denied = count(Skipped::Denied);
    if denied > 0 {
        warnings.push(crate::contracts::Warning::ImageSkipped {
            count: denied,
            cause: "local file access is off; pass --enable-local-file-access to allow it",
        });
    }
    for (cause, text) in [
        (
            Skipped::NoBase,
            "the document has no directory to resolve a relative source \
             against; it was read from standard input, so use a file input \
             or an inline data: source",
        ),
        (
            Skipped::Disabled,
            "images are off; the alt text was drawn instead",
        ),
        (
            Skipped::EscapesDirectory,
            "it refers outside the document's directory",
        ),
        (
            Skipped::OutsideRoot,
            "its resolved path is outside the permitted asset root",
        ),
        (Skipped::NotFound, "the file was not found"),
        (
            Skipped::TooLarge,
            "the file is larger than the image ceiling",
        ),
        (Skipped::Unreadable, "the file could not be read"),
        (
            Skipped::OverBudget,
            "the document's image budget is already spent",
        ),
    ] {
        let seen = count(cause);
        if seen > 0 {
            warnings.push(crate::contracts::Warning::ImageSkipped {
                count: seen,
                cause: text,
            });
        }
    }

    let mut named: Vec<(&'static str, usize)> = Vec::new();
    for cause in skipped {
        if let Skipped::Refused(what) = cause {
            match named.iter_mut().find(|(seen, _)| *seen == *what) {
                Some((_, count)) => *count = count.saturating_add(1),
                None => named.push((what, 1)),
            }
        }
    }
    for (what, count) in named {
        warnings.push(crate::contracts::Warning::ImageSkipped { count, cause: what });
    }
}

fn document_facts(options: &RenderOptions) -> crate::contracts::DocumentFacts {
    crate::contracts::DocumentFacts {
        title: options
            .furniture_facts
            .title
            .clone()
            .or_else(|| options.title.clone()),
        ..options.furniture_facts.clone()
    }
}

fn warn_if_boxes_left_the_sheet(
    fragments: &crate::contracts::FragmentTree,
    intent: &crate::contracts::RenderingIntent,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    if fragments.overrun.0 > 0 {
        warnings.push(crate::contracts::Warning::TextReachesPastTheSheet {
            count: fragments.overrun.0,

            worst: fragments.overrun.1 * intent.output.get(),
        });
    }
    let Some(worst) = fragments.escaped.worst() else {
        return;
    };
    warnings.push(crate::contracts::Warning::BoxOutsideTheSheet {
        count: fragments.escaped.count(),

        worst: worst.distance * intent.output.get(),
        edge: worst.edge,

        remedy: match worst.cause {
            crate::layout::EscapeCause::DeclaredWidth => {
                "a declared width exceeds the page; reduce it or widen the page"
            }
            crate::layout::EscapeCause::Displacement => {
                "the box is pushed off the paper rather than sized off it; \
                 check for a negative margin or offset"
            }
            crate::layout::EscapeCause::Solved => {
                "the content cannot be narrowed by a page flag; change the document"
            }
        },
    });
}

fn warn_if_images_were_fitted(
    fragments: &crate::contracts::FragmentTree,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    let count = fragments.refitted.0;
    if count == 0 {
        return;
    }
    let smallest = fragments.refitted.1.clamp(0.0, 1.0);
    warnings.push(crate::contracts::Warning::ImageScaledToFit { count, smallest });
}

fn warn_about_the_inline_axis(
    fragments: &crate::contracts::FragmentTree,
    intent: &crate::contracts::RenderingIntent,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    warn_if_boxes_left_the_sheet(fragments, intent, warnings);
    warn_if_images_were_fitted(fragments, warnings);
}

fn acquire_images(
    box_tree: &mut crate::contracts::BoxTree,
    world: &crate::contracts::World<'_>,
    assets: &mut crate::contracts::Assets,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    let mut skipped = Vec::new();
    crate::contracts::resolve_tree(&mut box_tree.root, world, assets, &mut skipped);
    report_skipped_images(&skipped, warnings);

    if assets.profiles_ignored() > 0 {
        warnings.push(crate::contracts::Warning::ImageColourProfileIgnored {
            count: assets.profiles_ignored(),
        });
    }
}
