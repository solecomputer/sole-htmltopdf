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
#[must_use = "rendering failures must be handled"]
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
        fragment_sources,
        intent,
        furniture,
        assets,
    } = body_preparer(&options).prepare(
        styled,
        image_base.as_deref(),
        host,
        crate::contracts::BodyResources::Isolated,
        &mut warnings,
    )?;

    let mut furnitures = crate::contracts::PageFurnitures::new(&furniture, &options.furniture);

    let band_settings = BandSettings {
        max_input_bytes: options.max_input_bytes,
        max_nodes: options.max_nodes,
        max_depth: options.max_depth,
        encoding: options.encoding,
        colours: options.colours,
        header_html: options.header_html.as_ref(),
        footer_html: options.footer_html.as_ref(),
        media: medium.unzoomed(),
        internal_links: options.internal_links,
        column_gaps: crate::intent::percent_column_gaps(&options),
        box_widths: crate::intent::box_width_rules(&options),
        presentational_hints: crate::intent::presentational_hint_rules(&options),
        modern_sheet: crate::intent::modern_sheet_rules(&options),
        table_height: crate::intent::table_height_rules(&options),
    };
    refuse_network_bands(&band_settings)?;
    let subdocuments = read_band_sources(
        &band_settings,
        host,
        &mut furnitures,
        &assets.fonts,
        prepared.caller_bytes,
        &mut warnings,
        &mut link_refusals,
    );

    let document_facts = document_facts(&options);

    let mut allowance = crate::contracts::Allowance::new(crate::contracts::MAX_PAGES);
    let mut pages = paginate_body(
        fragments,
        furniture.progression(),
        &intent,
        &mut warnings,
        &mut allowance,
    )?;

    let completed = crate::contracts::CompletedRanges::try_from_pages(std::iter::once(&pages))
        .ok_or(Error::InvalidPageSpan)?;
    let span = completed.get(0).ok_or(Error::InvalidPageSpan)?;

    stamp_furniture(
        &mut pages,
        furnitures,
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
    let destinations = crate::fragments::resolve_document(
        &fragment_sources,
        &pages.pages,
        options.internal_links,
        &mut link_refusals,
    );

    let bookmarks = crate::bookmarks::outline(
        fragment_sources.headings(),
        &pages.pages,
        options.bookmarks,
        options.bookmark_depth,
    );
    let title = options.title;
    let display_list = display::build(
        pages,
        intent.physical_page,
        intent.layout_margin.left,
        intent.output,
        &destinations,
        bookmarks,
    )?;
    finish(
        display_list,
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
    furniture: &crate::contracts::PageFurniture,
    warnings: &mut Vec<Warning>,
) -> Result<crate::contracts::RenderingIntent, Error> {
    let baseline = options.baseline_page_geometry();
    let author_requested = author_page.has_refusable_geometry();
    let (selected, author_contributed) = options.authored_page_geometry(author_page);
    let modern = matches!(options.mode, crate::contracts::RenderMode::Modern);
    let selected = if modern {
        selected
    } else {
        if author_requested {
            warnings.push(Warning::AuthorPageIgnored {
                reason: "the wkhtmltopdf profile keeps caller page geometry",
            });
        }
        baseline
    };
    let (margins, not_applied) =
        page_class_margins(options, author_page, furniture, selected, modern);
    match intent::resolve_frames(options, selected.size, margins) {
        Ok(intent) => {
            note_margins_not_applied(not_applied, warnings);
            Ok(intent)
        }
        Err(Error::PageMarginsExceedPage { .. }) if author_contributed => {
            warnings.push(Warning::AuthorPageIgnored {
                reason: "the authored size and margins leave no usable content area; the caller's or default base geometry was used, with each page-context margin that fits it",
            });

            let (margins, not_applied) = page_class_margins(
                options,
                crate::contracts::AuthorPage::default(),
                furniture,
                baseline,
                modern,
            );
            note_margins_not_applied(not_applied, warnings);
            intent::resolve_frames(options, baseline.size, margins)
        }
        Err(error) => Err(error),
    }
}

fn note_margins_not_applied(not_applied: Vec<String>, warnings: &mut Vec<Warning>) {
    if !not_applied.is_empty() {
        warnings.push(Warning::PageContextMarginNotApplied {
            count: not_applied.len(),
            examples: not_applied,
        });
    }
}

fn page_class_margins(
    options: &RenderOptions,
    author_page: crate::contracts::AuthorPage,
    furniture: &crate::contracts::PageFurniture,
    selected: crate::contracts::PageGeometry,
    modern: bool,
) -> (crate::contracts::ClassMargins, Vec<String>) {
    use crate::contracts::{Edges, PageClass, PageEdge};

    const CLASSES: [PageClass; 3] = [PageClass::First, PageClass::Left, PageClass::Right];

    const EDGES: [(PageEdge, &str); 4] = [
        (PageEdge::Top, "top"),
        (PageEdge::Bottom, "bottom"),
        (PageEdge::Left, "left"),
        (PageEdge::Right, "right"),
    ];
    let base = selected.margin;
    let mut margins = crate::contracts::ClassMargins::uniform(base);
    let mut not_applied = Vec::new();
    if !modern {
        for class in CLASSES {
            for (edge, name) in EDGES {
                if furniture.context_declares(class, edge) {
                    not_applied.push(format!(
                        "{name} margin of {} (the wkhtmltopdf profile keeps caller page geometry)",
                        class.label()
                    ));
                }
            }
        }
        return (margins, not_applied);
    }

    let resolved: Vec<(PageClass, Edges)> = CLASSES
        .into_iter()
        .map(|class| {
            let (geometry, _) =
                options.authored_page_geometry(furniture.class_geometry(class, author_page));
            (class, geometry.margin)
        })
        .collect();
    let base_total = crate::contracts::horizontal_total(base);
    let horizontal_agree = resolved.iter().all(|(_, edges)| {
        crate::contracts::matches_total(crate::contracts::horizontal_total(*edges), base_total)
    });
    for (class, resolved_edges) in resolved {
        let label = class.label();
        let class_total = crate::contracts::horizontal_total(resolved_edges);

        let (left, right) = if horizontal_agree {
            (resolved_edges.left, resolved_edges.right)
        } else {
            (base.left, base.right)
        };
        let applied = Edges {
            top: resolved_edges.top,
            right,
            bottom: resolved_edges.bottom,
            left,
        };

        let mut vertical_checked: Vec<&str> = Vec::new();
        for (edge, name) in EDGES {
            if !furniture.context_declares(class, edge) {
                continue;
            }
            if options.caller_sets_margin(edge) {
                not_applied.push(format!(
                    "{name} margin of {label} (the caller's value is used)"
                ));
                continue;
            }

            if matches!(edge, PageEdge::Left | PageEdge::Right) && !horizontal_agree {
                not_applied.push(format!(
                    "{name} margin of {label} (its left and right total {class_total:.2}pt, the base page's {base_total:.2}pt: left and right must total the same on every page)"
                ));
                continue;
            }
            if matches!(edge, PageEdge::Top | PageEdge::Bottom) {
                vertical_checked.push(name);
            }
        }

        let class_margin = if crate::contracts::UsableHeight::new(selected.size, applied).is_ok() {
            applied
        } else {
            for name in vertical_checked {
                not_applied.push(format!(
                    "{name} margin of {label} (no content band would remain)"
                ));
            }
            Edges {
                top: base.top,
                bottom: base.bottom,
                ..applied
            }
        };
        match class {
            PageClass::First => margins.first = class_margin,
            PageClass::Left => margins.left = class_margin,
            PageClass::Right => margins.right = class_margin,
        }
    }
    (margins, not_applied)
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

        let fragment_sources = std::mem::take(&mut styled.fragments);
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

        let intent = resolve_page_intent(options, author_page, &css_furniture, warnings)?;

        let world = crate::contracts::World {
            host,
            base: image_base,
            images: options.images,

            container: intent.usable_width.extent(),

            usable: intent.frames.tallest().get(),
        };
        acquire_images(&mut box_tree, &world, &mut assets, warnings);
        if let Some(images) = image_allowance {
            *images = std::mem::take(&mut assets.images);
        }

        let fragments = layout::flow(
            box_tree,
            intent.usable_width,
            paper_in_layout(&intent)?,
            intent.usable_height,
        )?;
        if fragments.flattened {
            warnings.push(crate::contracts::Warning::FlattenedBlock);
        }
        warn_about_the_inline_axis(&fragments, warnings);
        Ok(crate::contracts::PreparedLayout {
            fragments,
            fragment_sources,
            intent,
            furniture: css_furniture,
            assets,
        })
    }
}

fn finish(
    display_list: crate::contracts::DisplayList,

    title: Option<&str>,
    assets: &crate::contracts::Assets,
    mut warnings: Vec<Warning>,
    link_refusals: LinkRefusals,
    output_policy: OutputPolicy,
) -> Result<RenderOutcome, Error> {
    let written: pdf::Written = pdf::write(display_list, title, assets, output_policy)?;
    warnings.extend(written.warnings);
    warnings.extend(assets.fonts.shaping_warnings());
    if let Some(warning) = link_refusals.into_warning() {
        warnings.push(warning);
    }
    Ok(RenderOutcome {
        pdf: written.pdf,
        warnings,
    })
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
        cascade::CascadePolicy {
            links: LinkPolicy::External,
            svg: crate::intent::svg_drawing(options),
            column_gaps: crate::intent::percent_column_gaps(options),
            box_widths: crate::intent::box_width_rules(options),
            presentational_hints: crate::intent::presentational_hint_rules(options),
            modern_sheet: crate::intent::modern_sheet_rules(options),
            table_height: crate::intent::table_height_rules(options),
        },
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
        crate::contracts::PageFurniture,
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
    (
        MediaEnvironment {
            paper: options.baseline_page_geometry().size,
            medium,
            resolution,
        },
        warning,
    )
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
    report_causes(
        skipped,
        "images are off; the alt text was drawn instead",
        |count, cause| crate::contracts::Warning::ImageSkipped { count, cause },
        warnings,
    );
}

fn report_skipped_markers(
    skipped: &[crate::contracts::Skipped],
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    report_causes(
        skipped,
        "images are off; the list marker type stood in for the picture",
        |count, cause| crate::contracts::Warning::MarkerImageNotDrawn { count, cause },
        warnings,
    );
}

fn report_causes(
    skipped: &[crate::contracts::Skipped],
    disabled: &'static str,
    warn: fn(usize, &'static str) -> crate::contracts::Warning,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    use crate::contracts::Skipped;
    let count = |wanted: Skipped| skipped.iter().filter(|cause| **cause == wanted).count();

    let denied = count(Skipped::Denied);
    if denied > 0 {
        warnings.push(warn(
            denied,
            "local file access is off; pass --enable-local-file-access to allow it",
        ));
    }
    for (cause, text) in [
        (
            Skipped::NoBase,
            "the document has no directory to resolve a relative source \
             against; it was read from standard input, so use a file input \
             or an inline data: source",
        ),
        (Skipped::Disabled, disabled),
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
            warnings.push(warn(seen, text));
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
        warnings.push(warn(count, what));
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

const ALL_CLASSES: [crate::contracts::PageClass; 3] = [
    crate::contracts::PageClass::First,
    crate::contracts::PageClass::Left,
    crate::contracts::PageClass::Right,
];

fn paper_in_layout(
    intent: &crate::contracts::RenderingIntent,
) -> Result<crate::contracts::UsableWidth, crate::contracts::Error> {
    shared_paper(intent, &ALL_CLASSES)
}

fn shared_paper(
    intent: &crate::contracts::RenderingIntent,
    classes: &[crate::contracts::PageClass],
) -> Result<crate::contracts::UsableWidth, crate::contracts::Error> {
    if classes.is_empty() {
        return Err(crate::contracts::Error::InvalidPageSpan);
    }
    let lefts = classes
        .iter()
        .map(|class| intent.frames.of_class(*class).margin().left.get());
    let least = lefts.clone().fold(f32::INFINITY, f32::min);
    let most = lefts.fold(f32::NEG_INFINITY, f32::max);
    let scale = intent.output.get();
    crate::contracts::UsableWidth::span(
        intent.layout_margin.left.get() - least / scale,
        (intent.physical_page.width().get() - (most - least)) / scale,
    )
}

#[must_use = "pagination and sheet geometry failures must be handled"]
pub(crate) fn paginate_body(
    mut fragments: crate::contracts::FragmentTree,
    progression: crate::contracts::Progression,
    intent: &crate::contracts::RenderingIntent,
    warnings: &mut Vec<Warning>,
    allowance: &mut crate::contracts::Allowance<crate::contracts::JobPages>,
) -> Result<crate::contracts::Pages, Error> {
    let escaped = std::mem::take(&mut fragments.escaped);
    let overrun = std::mem::take(&mut fragments.overrun);
    let pages = paginate::paginate_budgeted(
        fragments,
        progression,
        intent.layout_page,
        intent.frames,
        warnings,
        allowance,
    )?;
    let paper = shared_paper(intent, &classes_in_use(&pages))?;
    warn_if_boxes_left_the_sheet(&escaped, &overrun, paper, intent, warnings);
    Ok(pages)
}

fn classes_in_use(pages: &crate::contracts::Pages) -> Vec<crate::contracts::PageClass> {
    ALL_CLASSES
        .into_iter()
        .filter(|class| {
            (0..pages.pages.len())
                .any(|index| crate::contracts::PageClass::of_index(index) == *class)
        })
        .collect()
}

fn warn_if_boxes_left_the_sheet(
    escaped: &crate::layout::Escapes,
    overrun: &crate::layout::LineOverruns,
    paper: crate::contracts::UsableWidth,
    intent: &crate::contracts::RenderingIntent,
    warnings: &mut Vec<crate::contracts::Warning>,
) {
    if let Some(lines) = overrun.judged(paper) {
        warnings.push(crate::contracts::Warning::TextReachesPastTheSheet {
            count: lines.count,

            worst: lines.worst * intent.output.get(),
        });
    }
    let Some(judged) = escaped.judged(paper) else {
        return;
    };
    let worst = judged.worst;
    warnings.push(crate::contracts::Warning::BoxOutsideTheSheet {
        count: judged.count,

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
    warnings: &mut Vec<crate::contracts::Warning>,
) {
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
    let mut markers_skipped = Vec::new();
    crate::contracts::resolve_markers(&mut box_tree.root, world, assets, &mut markers_skipped);
    report_skipped_markers(&markers_skipped, warnings);

    if assets.profiles_ignored() > 0 {
        warnings.push(crate::contracts::Warning::ImageColourProfileIgnored {
            count: assets.profiles_ignored(),
        });
    }
    if assets.animations_stilled() > 0 {
        warnings.push(crate::contracts::Warning::ImageAnimationStilled {
            count: assets.animations_stilled(),
        });
    }
    if assets.orientations_unread() > 0 {
        warnings.push(crate::contracts::Warning::ImageOrientationUnread {
            count: assets.orientations_unread(),
        });
    }
    if assets.cmyk_converted() > 0 {
        warnings.push(crate::contracts::Warning::ImageCmykConverted {
            count: assets.cmyk_converted(),
        });
    }
}
