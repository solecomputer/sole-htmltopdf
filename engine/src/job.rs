use std::borrow::Cow;
use std::num::NonZeroUsize;
use std::path::Path;

use crate::contracts::{
    BandPreparation, BandSettings, BandSource, BandWork, BodyPreparation, BodyResources,
    CallerStylesheets, CompletedRanges, DocumentAssets, DocumentBase, DocumentContext,
    DocumentDisplay, DocumentDisplays, DocumentJob, Error, HostError, InputRef, JobAllowances,
    JobDecisions, JoinedWritten, LoadedBands, OutputPolicy, PreparedDocument, RenderHost,
    RenderOptions, RenderOutcome, Requester, Warning,
};

struct JobRunner<'a, H, B> {
    options: &'a RenderOptions,
    host: &'a H,
    body: &'a B,
    decisions: JobDecisions,
}

struct LoadedDocument<'a> {
    input: &'a InputRef,
    occurrence: NonZeroUsize,
    bytes: Vec<u8>,
    origin: String,
}

struct CompiledBodies<'a> {
    documents: Vec<PreparedDocument<'a>>,
}

#[must_use]
pub(crate) fn document_job<'a>(
    options: &'a RenderOptions,
    host: &'a impl RenderHost,
    body: &'a impl BodyPreparation,
    decisions: JobDecisions,
) -> impl DocumentJob + 'a {
    JobRunner {
        options,
        host,
        body,
        decisions,
    }
}

impl<H: RenderHost, B: BodyPreparation> DocumentJob for JobRunner<'_, H, B> {
    fn render(
        mut self,
        inputs: &[InputRef],
        sheets: CallerStylesheets,
    ) -> Result<RenderOutcome, Error> {
        if inputs.is_empty() {
            return Err(Error::NoInput);
        }
        crate::contracts::refuse_network_bands(&self.band_settings())?;
        let mut warnings = std::mem::take(&mut self.decisions.warnings);
        let mut budget = JobAllowances::new(self.options.max_input_bytes, self.options.max_nodes);
        let loaded = self.load_documents(inputs, &mut budget, &mut warnings)?;
        let body_bytes = budget.caller.spent();
        let supplied = crate::inputs::prepare(
            &[],
            self.options,
            self.host,
            body_bytes,
            sheets.author,
            sheets.user,
        )?;
        budget
            .caller
            .debit(supplied.caller_bytes.saturating_sub(body_bytes));
        let bands = self.load_bands(&mut budget, &mut warnings);
        let bodies =
            self.prepare_documents(loaded, &supplied.sheets, &mut budget, &mut warnings)?;
        let displays = self.finish_documents(bodies, &bands, &mut budget, &mut warnings)?;
        let written: JoinedWritten = crate::contracts::write_documents(
            displays,
            self.options.title.as_deref(),
            OutputPolicy::from_options(self.options),
        )?;
        for document in written.documents {
            extend_warnings(&mut warnings, document.occurrence, document.warnings);
        }
        Ok(RenderOutcome {
            pdf: written.pdf,
            warnings,
        })
    }
}

impl<H: RenderHost, B: BodyPreparation> JobRunner<'_, H, B> {
    fn load_documents<'i>(
        &self,
        inputs: &'i [InputRef],
        budget: &mut JobAllowances,
        warnings: &mut Vec<Warning>,
    ) -> Result<Vec<LoadedDocument<'i>>, Error> {
        let mut loaded = Vec::new();
        let mut failures = Vec::new();
        for (index, input) in inputs.iter().enumerate() {
            let occurrence = NonZeroUsize::MIN.saturating_add(index);
            let room = budget.caller.remaining();
            let bytes = match input {
                InputRef::Inline { bytes, .. } => {
                    if bytes.len() > room {
                        return Err(document_error(
                            input,
                            occurrence,
                            Error::InputTooLarge {
                                limit: self.options.max_input_bytes,
                            },
                        ));
                    }

                    bytes.clone()
                }
                InputRef::Path(path) => match self.host.read_primary_document(path, room) {
                    Ok(bytes) => bytes,
                    Err(cause @ (HostError::NotFound { .. } | HostError::Unreadable { .. })) => {
                        extend_warnings(
                            warnings,
                            occurrence,
                            [Warning::ResourceSkipped {
                                path: path.display().to_string(),
                                cause: cause.to_string(),
                            }],
                        );
                        failures.push(document_error(input, occurrence, Error::Host(cause)));
                        continue;
                    }
                    Err(
                        cause @ (HostError::Denied { .. }
                        | HostError::AccessDisabled { .. }
                        | HostError::OutsideRoot { .. }
                        | HostError::UnverifiableScope { .. }
                        | HostError::TooLarge { .. }),
                    ) => {
                        return Err(document_error(input, occurrence, Error::Host(cause)));
                    }
                },
            };
            if bytes.len() > room {
                return Err(document_error(
                    input,
                    occurrence,
                    Error::InputTooLarge {
                        limit: self.options.max_input_bytes,
                    },
                ));
            }
            budget.caller.debit(bytes.len());
            loaded.push(LoadedDocument {
                input,
                occurrence,
                bytes,
                origin: origin(input),
            });
        }
        if loaded.is_empty() {
            return Err(Error::AllDocumentsFailed { causes: failures });
        }
        Ok(loaded)
    }

    fn load_bands(
        &self,
        budget: &mut JobAllowances,
        warnings: &mut Vec<Warning>,
    ) -> LoadedBands<'_> {
        LoadedBands {
            top: self.load_band(self.options.header_html.as_ref(), "top", budget, warnings),
            bottom: self.load_band(
                self.options.footer_html.as_ref(),
                "bottom",
                budget,
                warnings,
            ),
        }
    }

    fn load_band<'s>(
        &self,
        source: Option<&'s BandSource>,
        named: &'static str,
        budget: &mut JobAllowances,
        warnings: &mut Vec<Warning>,
    ) -> Option<Cow<'s, str>> {
        let source = source?;
        let room = budget.caller.remaining();
        let result = match source {
            BandSource::Markup(text) => {
                if text.len() > room {
                    Err(Error::InputTooLarge {
                        limit: self.options.max_input_bytes,
                    })
                } else {
                    budget.caller.debit(text.len());
                    Ok(Cow::Borrowed(text.as_str()))
                }
            }
            BandSource::Path(path) => self
                .host
                .read_file(path, room, Requester::Caller)
                .map_err(Error::Host)
                .and_then(|bytes| {
                    let length = bytes.len();
                    budget.caller.debit(length);
                    if length > room {
                        return Err(Error::InputTooLarge {
                            limit: self.options.max_input_bytes,
                        });
                    }
                    String::from_utf8(bytes)
                        .map(Cow::Owned)
                        .map_err(|error| Error::NotUtf8 {
                            origin: path.display().to_string(),
                            position: error.utf8_error().valid_up_to(),
                        })
                }),
        };
        match result {
            Ok(text) => Some(text),
            Err(error) => {
                warnings.push(Warning::FurnitureDocumentRefused {
                    band: named,
                    reason: error.to_string(),
                });
                None
            }
        }
    }

    fn prepare_documents<'i>(
        &self,
        loaded: Vec<LoadedDocument<'i>>,
        supplied: &crate::contracts::SuppliedStylesheets,
        budget: &mut JobAllowances,
        warnings: &mut Vec<Warning>,
    ) -> Result<CompiledBodies<'i>, Error> {
        let mut documents = Vec::new();
        let mut common_furniture = None;
        for document in loaded {
            let input = document.input;
            let occurrence = document.occurrence;
            let scoped = ScopedHost {
                host: self.host,
                input,
            };
            let base = document_base(input, self.options.asset_root.as_deref());
            let image_base = match &base {
                DocumentBase::Directory(path) => Some(path.as_path()),
                DocumentBase::None => None,
            };
            let mut body_warnings = Vec::new();

            let parser_base = base.clone();
            let (dom, parse_warnings) = crate::parse::parse_budgeted(
                document.bytes,
                &document.origin,
                parser_base,
                &mut budget.nodes,
                self.options.max_depth,
                self.options.encoding,
            )
            .map_err(|error| document_error(input, occurrence, error))?;
            body_warnings.extend(parse_warnings);
            let linked = crate::contracts::resolve_linked_texts_budgeted(
                &dom,
                &scoped,
                self.decisions.medium,
                &mut body_warnings,
                &mut budget.linked,
            );
            let cascaded = crate::contracts::cascade_with_borrowed_sheets(
                dom,
                linked.slots,
                self.options.colours,
                self.decisions.medium,
                crate::cascade::CascadePolicy {
                    links: crate::contracts::LinkPolicy::External,
                    svg: crate::intent::svg_drawing(self.options),
                    column_gaps: crate::intent::percent_column_gaps(self.options),
                    box_widths: crate::intent::box_width_rules(self.options),
                    presentational_hints: crate::intent::presentational_hint_rules(self.options),
                    modern_sheet: crate::intent::modern_sheet_rules(self.options),
                    table_height: crate::intent::table_height_rules(self.options),
                },
                None,
                &supplied.borrowed(),
            )
            .map_err(|error| document_error(input, occurrence, error))?;
            if common_furniture.is_none() {
                common_furniture = Some(cascaded.supplied_furniture);
                warnings.extend(cascaded.supplied_warnings);
            }
            body_warnings.extend(cascaded.warnings);

            let mut styled = cascaded.styled;
            if let Some(common) = common_furniture.as_ref() {
                styled.furniture.absorb(common.clone());
            }
            let prepared = self
                .body
                .prepare(
                    styled,
                    image_base,
                    &scoped,
                    BodyResources::Shared {
                        fonts: &mut budget.fonts,
                        images: &mut budget.images,
                    },
                    &mut body_warnings,
                )
                .map_err(|error| document_error(input, occurrence, error))?;
            let pages = crate::paginate::paginate_budgeted(
                prepared.fragments,
                prepared.furniture.progression(),
                prepared.intent.layout_page,
                prepared.intent.frames,
                &mut body_warnings,
                &mut budget.pages,
            )
            .map_err(|error| document_error(input, occurrence, error))?;
            documents.push(PreparedDocument {
                input,
                occurrence,
                pages,
                intent: prepared.intent,
                furniture: prepared.furniture,
                assets: prepared.assets,
                warnings: body_warnings,
                link_refusals: cascaded.link_refusals,
                fragment_sources: prepared.fragment_sources,
            });
        }

        if common_furniture.is_none() {
            return Err(Error::NoPages);
        }
        Ok(CompiledBodies { documents })
    }

    fn finish_documents(
        &self,
        bodies: CompiledBodies<'_>,
        bands: &LoadedBands<'_>,
        budget: &mut JobAllowances,
        warnings: &mut Vec<Warning>,
    ) -> Result<DocumentDisplays<'static>, Error> {
        let ranges = CompletedRanges::try_from_pages(
            bodies.documents.iter().map(|document| &document.pages),
        )
        .ok_or(Error::InvalidPageSpan)?;
        let mut packets = Vec::new();
        for (index, mut document) in bodies.documents.into_iter().enumerate() {
            let scoped = ScopedHost {
                host: self.host,
                input: document.input,
            };

            let mut furnitures =
                crate::contracts::PageFurnitures::new(&document.furniture, &self.options.furniture);
            let settings = self.band_settings();
            let subdocuments = crate::contracts::band_preparer(&settings, &scoped).compile(
                bands,
                &mut furnitures,
                &document.assets.fonts,
                &mut BandWork {
                    nodes: &mut budget.nodes,
                    linked: &mut budget.linked,
                    warnings: &mut document.warnings,
                    link_refusals: &mut document.link_refusals,
                },
            );

            let mut facts = self.decisions.facts.clone();
            if facts.source.is_none()
                && let InputRef::Path(path) = document.input
            {
                facts.source = Some(path.display().to_string());
            }
            crate::contracts::stamp_furniture(
                &mut document.pages,
                furnitures,
                &subdocuments,
                document.intent.usable_height,
                &document.intent,
                &crate::compose::Templating {
                    document: &facts,
                    bindings: &self.options.furniture_bindings,
                    span: ranges.get(index).ok_or(Error::InvalidPageSpan)?,
                    notices: crate::contracts::TemplateNotices::All,
                },
                &mut document.warnings,
            )
            .map_err(|error| document_error(document.input, document.occurrence, error))?;
            document
                .warnings
                .extend(document.assets.fonts.shaping_warnings());

            let destinations = crate::fragments::resolve_document(
                &document.fragment_sources,
                &document.pages.pages,
                self.options.internal_links,
                &mut document.link_refusals,
            );
            if let Some(warning) = document.link_refusals.into_warning() {
                document.warnings.push(warning);
            }
            extend_warnings(warnings, document.occurrence, document.warnings);
            let bookmarks = crate::bookmarks::outline(
                document.fragment_sources.headings(),
                &document.pages.pages,
                self.options.bookmarks,
                self.options.bookmark_depth,
            );
            let list = crate::display::build(
                document.pages,
                document.intent.physical_page,
                document.intent.layout_margin.left,
                document.intent.output,
                &destinations,
                bookmarks,
            )
            .map_err(|error| document_error(document.input, document.occurrence, error))?;
            packets.push(DocumentDisplay {
                occurrence: document.occurrence,
                list,
                assets: DocumentAssets::Owned(Box::new(document.assets)),
            });
        }
        let mut packets = packets.into_iter();
        Ok(DocumentDisplays {
            first: packets.next().ok_or(Error::NoPages)?,
            rest: packets.collect(),
        })
    }

    fn band_settings(&self) -> BandSettings<'_> {
        BandSettings {
            max_input_bytes: self.options.max_input_bytes,
            max_nodes: self.options.max_nodes,
            max_depth: self.options.max_depth,
            encoding: self.options.encoding,
            colours: self.options.colours,
            header_html: self.options.header_html.as_ref(),
            footer_html: self.options.footer_html.as_ref(),
            media: self.decisions.medium.unzoomed(),
            internal_links: self.options.internal_links,
            column_gaps: crate::intent::percent_column_gaps(self.options),
            box_widths: crate::intent::box_width_rules(self.options),
            presentational_hints: crate::intent::presentational_hint_rules(self.options),
            modern_sheet: crate::intent::modern_sheet_rules(self.options),
            table_height: crate::intent::table_height_rules(self.options),
        }
    }
}

struct ScopedHost<'a, H> {
    host: &'a H,
    input: &'a InputRef,
}

impl<H: RenderHost> RenderHost for ScopedHost<'_, H> {
    fn read_file(
        &self,
        path: &Path,
        max_bytes: usize,
        requester: Requester,
    ) -> Result<Vec<u8>, HostError> {
        match requester {
            Requester::Caller => self.host.read_file(path, max_bytes, Requester::Caller),
            Requester::Document => self.host.read_document_resource(
                path,
                max_bytes,
                match self.input {
                    InputRef::Path(owner) => DocumentContext::File(owner),
                    InputRef::Inline { .. } => DocumentContext::Inline,
                },
            ),
        }
    }
}

fn document_base(input: &InputRef, asset_root: Option<&Path>) -> DocumentBase {
    let directory = match input {
        InputRef::Path(path) => path.parent(),
        InputRef::Inline { .. } => asset_root,
    };
    directory.map_or(DocumentBase::None, |path| {
        DocumentBase::Directory(path.to_path_buf())
    })
}

fn origin(input: &InputRef) -> String {
    match input {
        InputRef::Path(path) => path.display().to_string(),

        InputRef::Inline { origin, .. } => origin.clone(),
    }
}

fn document_error(input: &InputRef, occurrence: NonZeroUsize, inner: Error) -> Error {
    Error::Document {
        occurrence,
        origin: origin(input),
        inner: Box::new(inner),
    }
}

fn extend_warnings(
    warnings: &mut Vec<Warning>,
    occurrence: NonZeroUsize,
    additional: impl IntoIterator<Item = Warning>,
) {
    warnings.extend(additional.into_iter().map(|inner| Warning::Document {
        occurrence,
        inner: Box::new(inner),
    }));
}
