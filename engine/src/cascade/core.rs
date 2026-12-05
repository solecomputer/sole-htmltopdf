use super::{
    ComputedStyle, Diagnostics, Dom, Error, FontSize, INITIAL_FONT_SIZE, INITIAL_MARGIN,
    SpacingEdges, StyledNode, StyledTree, Walk, Warning, css,
};

#[must_use = "cascade failure must be handled"]
pub(crate) fn cascade_in_environment(
    dom: Dom,
    linked_texts: Vec<Option<String>>,
    colours: crate::contracts::Colours,

    medium: crate::contracts::MediaEnvironment,
    link_policy: crate::contracts::LinkPolicy,

    seed: Option<crate::contracts::RootSeed>,
) -> Result<(StyledTree, Vec<Warning>, crate::contracts::LinkRefusals), Error> {
    let linked_texts = linked_texts
        .into_iter()
        .map(|source| {
            source.map(|text| crate::contracts::AuthorSheet {
                origin: "<linked stylesheet>".to_owned(),
                text,
                base: None,
            })
        })
        .collect();
    cascade_with_supplied_sheets(
        dom,
        linked_texts,
        colours,
        medium,
        link_policy,
        seed,
        crate::contracts::SuppliedStylesheets::default(),
    )
}

#[must_use = "cascade failures must be handled"]
pub(crate) fn cascade_with_supplied_sheets(
    dom: Dom,
    linked_texts: Vec<Option<crate::contracts::AuthorSheet>>,
    colours: crate::contracts::Colours,
    medium: crate::contracts::MediaEnvironment,
    link_policy: crate::contracts::LinkPolicy,
    seed: Option<crate::contracts::RootSeed>,
    supplied: crate::contracts::SuppliedStylesheets,
) -> Result<(StyledTree, Vec<Warning>, crate::contracts::LinkRefusals), Error> {
    let result = cascade_with_borrowed_sheets(
        dom,
        linked_texts,
        colours,
        medium,
        link_policy,
        seed,
        &supplied.borrowed(),
    );

    drop(supplied);
    let crate::contracts::CascadedBody {
        mut styled,
        supplied_furniture,
        mut warnings,
        supplied_warnings,
        link_refusals,
    } = result?;

    crate::css::merge_furniture(&mut styled.furniture, supplied_furniture);
    warnings.extend(supplied_warnings);
    Ok((styled, warnings, link_refusals))
}

#[allow(
    clippy::too_many_lines,
    reason = "one ordered traversal owns document sources and all cascade collectors"
)]
pub(crate) fn cascade_with_borrowed_sheets(
    dom: Dom,
    linked_texts: Vec<Option<crate::contracts::AuthorSheet>>,
    colours: crate::contracts::Colours,
    medium: crate::contracts::MediaEnvironment,
    link_policy: crate::contracts::LinkPolicy,
    seed: Option<crate::contracts::RootSeed>,
    supplied: &crate::contracts::BorrowedSuppliedStylesheets<'_>,
) -> Result<crate::contracts::CascadedBody, Error> {
    let style = initial_style(seed.as_ref())?;

    let Dom {
        root, sheets, base, ..
    } = dom;

    let mut diagnostics = Diagnostics::default();
    let mut link_refusals = crate::contracts::LinkRefusals::default();

    let mut rules: Vec<css::Rule> = Vec::new();
    let mut furniture = crate::contracts::Furniture::default();
    let mut author_page = crate::contracts::AuthorPage::default();
    let mut font_faces = Vec::new();
    let ua = css::parse_sheet(
        css::USER_AGENT_STYLESHEET,
        &css::StylesheetContext::new(css::Origin::UserAgent, medium),
    );

    debug_assert!(
        ua.refused_selectors.is_empty() && ua.malformed.is_empty(),
        "the user-agent stylesheet must parse cleanly"
    );
    rules.extend(ua.rules);

    let mut linked_texts = linked_texts.into_iter();
    for sheet in sheets {
        let (source, media) = match sheet {
            crate::contracts::SheetRef::Inline { text, media } => (
                Some(crate::contracts::AuthorSheet {
                    origin: "<style>".to_owned(),
                    text,
                    base: match &base {
                        crate::contracts::DocumentBase::Directory(path) => Some(path.clone()),
                        crate::contracts::DocumentBase::None => None,
                    },
                }),
                media,
            ),
            crate::contracts::SheetRef::Linked { media, .. } => {
                (linked_texts.next().flatten(), media)
            }
        };
        if let Some(list) = media.as_deref()
            && crate::css::media_admits(
                list,
                medium,
                &mut diagnostics.media_unsupported,
                &mut diagnostics.media_malformed,
            ) != crate::css::MediaAdmits::Yes
        {
            continue;
        }
        let Some(source) = source else {
            continue;
        };
        let sheet = css::parse_sheet(
            &source.text,
            &css::StylesheetContext::new(css::Origin::Author, medium),
        );
        append_font_faces(&mut font_faces, &sheet, &source);
        merge_diagnostics(&mut diagnostics, &sheet);

        if sheet.page.seen {
            crate::css::merge_furniture(&mut furniture, sheet.page.furniture);
            author_page.merge(sheet.page.author);
        }
        diagnostics.refused.merge(&sheet.page.refused);
        diagnostics.translated.merge(&sheet.page.translated);
        rules.extend(sheet.rules);
    }
    let mut supplied_furniture = crate::contracts::Furniture::default();
    let mut supplied_warnings = append_author_sheets(
        supplied.author,
        medium,
        &mut rules,
        &mut supplied_furniture,
        &mut author_page,
        &mut font_faces,
    );
    if let Some(user) = supplied.user {
        supplied_warnings.extend(append_user_sheet(user, medium, &mut rules));
    }

    let styled = Walk::new(
        &rules,
        &mut diagnostics,
        colours,
        link_policy,
        &mut link_refusals,
    )
    .style_node(&root, &style, None)
    .unwrap_or(StyledNode {
        tag: root.tag().map(str::to_owned),
        text: None,
        style,
        children: Vec::new(),
        image: None,
        link: None,
    });
    let warnings = diagnostics.into_warnings();
    Ok(crate::contracts::CascadedBody {
        supplied_furniture,
        styled: StyledTree {
            author_page,
            font_faces,
            furniture,
            root: styled,
        },
        warnings,
        supplied_warnings,
        link_refusals,
    })
}

fn append_font_faces(
    faces: &mut Vec<crate::font::FaceRequest>,
    sheet: &css::Sheet,
    source: &crate::contracts::AuthorSheet,
) {
    faces.extend(
        sheet
            .font_faces
            .iter()
            .cloned()
            .map(|rule| crate::font::FaceRequest {
                rule,
                base: source.base.clone(),
                origin: source.origin.clone(),
            }),
    );
}

fn merge_diagnostics(diagnostics: &mut Diagnostics, sheet: &css::Sheet) {
    let css::Sheet {
        rules: _,
        font_faces: _,
        user_at_rules: _,
        unsupported,
        malformed,
        unterminated,
        refused_selectors,
        page_selectors,
        page: _,
        media_unsupported,
        media_malformed,
        media_too_deep,
        translated,
    } = sheet;
    diagnostics.unsupported.merge(unsupported);
    diagnostics.malformed.merge(malformed);
    diagnostics.unterminated |= *unterminated;
    diagnostics.refused.merge(refused_selectors);
    diagnostics.page_selectors.merge(page_selectors);
    diagnostics.media_unsupported.merge(media_unsupported);
    diagnostics.media_malformed.merge(media_malformed);
    diagnostics.media_too_deep = diagnostics.media_too_deep.saturating_add(*media_too_deep);
    diagnostics.translated.merge(translated);
}

fn append_author_sheets(
    author_sheets: &[crate::contracts::AuthorSheet],
    medium: crate::contracts::MediaEnvironment,
    rules: &mut Vec<css::Rule>,
    furniture: &mut crate::contracts::Furniture,
    author_page: &mut crate::contracts::AuthorPage,
    font_faces: &mut Vec<crate::font::FaceRequest>,
) -> Vec<Warning> {
    let mut warnings = Vec::new();
    for supplied in author_sheets {
        let sheet = css::parse_sheet(
            &supplied.text,
            &css::StylesheetContext::new(css::Origin::Author, medium),
        );
        append_font_faces(font_faces, &sheet, supplied);
        let mut supplied_diagnostics = Diagnostics::default();
        merge_diagnostics(&mut supplied_diagnostics, &sheet);
        if sheet.page.seen {
            crate::css::merge_furniture(furniture, sheet.page.furniture);
            author_page.merge(sheet.page.author);
        }
        supplied_diagnostics.refused.merge(&sheet.page.refused);
        supplied_diagnostics
            .translated
            .merge(&sheet.page.translated);
        rules.extend(sheet.rules);
        let issues = supplied_diagnostics
            .into_warnings()
            .into_iter()
            .map(|warning| warning.to_string())
            .collect::<Vec<_>>();
        if !issues.is_empty() {
            warnings.push(Warning::StylesheetDiagnostics {
                path: supplied.origin.clone(),
                issues,
            });
        }
    }
    warnings
}

fn append_user_sheet(
    supplied: &crate::contracts::UserSheet,
    medium: crate::contracts::MediaEnvironment,
    rules: &mut Vec<css::Rule>,
) -> Vec<Warning> {
    let sheet = css::parse_sheet(
        &supplied.text,
        &css::StylesheetContext::new(css::Origin::User, medium),
    );
    let mut diagnostics = Diagnostics::default();
    merge_diagnostics(&mut diagnostics, &sheet);
    let mut issues = diagnostics
        .into_warnings()
        .into_iter()
        .map(|warning| warning.to_string())
        .collect::<Vec<_>>();
    if !sheet.user_at_rules.is_empty() {
        issues.push(format!(
            "{} user-origin page/font-face block(s) are not supported (for example: {}); their contents were not applied",
            sheet.user_at_rules.total, sheet.user_at_rules.samples.join(", "),
        ));
    }

    rules.extend(sheet.rules);
    if issues.is_empty() {
        Vec::new()
    } else {
        vec![Warning::StylesheetDiagnostics {
            path: supplied.origin.clone(),
            issues,
        }]
    }
}

fn initial_style(seed: Option<&crate::contracts::RootSeed>) -> Result<ComputedStyle, Error> {
    Ok(ComputedStyle {
        font_size: match seed.and_then(|seed| seed.font_size) {
            Some(size) => size,
            None => FontSize::try_new(INITIAL_FONT_SIZE)?,
        },
        margin: SpacingEdges::uniform(crate::contracts::Spacing::points(INITIAL_MARGIN)),
        padding: SpacingEdges::default(),
        line_height: crate::contracts::Spacing::em(css::NORMAL_LINE_HEIGHT),
        border: crate::contracts::BorderEdges::default(),
        width: crate::contracts::Width::Auto,
        box_sizing: crate::contracts::BoxSizing::ContentBox,
        display: crate::contracts::Display::Block,
        flex_container: crate::contracts::FlexContainerStyle::default(),
        flex_item: crate::contracts::FlexItemStyle::default(),
        text_align: crate::contracts::TextAlign::Left,
        font_family: seed
            .and_then(|seed| seed.font_family)
            .unwrap_or(crate::contracts::FontFamily::Times),
        font_families: std::sync::Arc::from([]),
        font_weight: crate::contracts::FontWeight::Normal,
        font_style: crate::contracts::FontStyle::Normal,
        colour: seed
            .and_then(|seed| seed.colour)
            .unwrap_or(crate::contracts::Rgb::BLACK),
        surface: crate::contracts::Surface::Canvas,
        paints: false,
    })
}
