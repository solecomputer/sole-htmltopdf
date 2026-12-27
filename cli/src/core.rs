use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sole_htmltopdf::{InputRef, PageSize, RenderOptions};

use crate::contracts::{
    Destination, Error, Invocation, LocalGrant, Notice, Orientation, Request, Source,
};
use crate::destination;
use crate::flags;
use crate::host::{FileIdentity, LocalFiles, NativeHost};
use crate::invocation;

#[derive(Debug)]
struct PreparedRender {
    options: RenderOptions,
    furniture_notices: Vec<String>,
}

const VERSION: &str = concat!(
    "sole-htmltopdf ",
    env!("CARGO_PKG_VERSION"),
    " (recognises wkhtmltopdf 0.12.6 option grammar; not feature-complete)"
);

const HELP: &str = "\
usage: sole-htmltopdf [OPTION]... <input>... <output>

  <input>   file path, or - for stdin
  <output>  file path, or - for stdout. A named pipe, a directory, another
            device, or a descriptor name such as /dev/stdout is refused; the null
            device, or a pipe open for writing alone on another descriptor, is
            written to.

This version recognises wkhtmltopdf 0.12.6's documented option grammar.
Ordinary inputs render in caller order,
each starting fresh pages with shared global options. A cover renders only
when no page is present. Skipped covers and TOC are named on stderr.
For multiple inputs, unreadable bodies are skipped; all unreadable, encoding,
policy and primary byte/node/page limits stop the job. Required caller CSS failures stop it too.
Numbering spans the complete job; [webpage] names each file, or stays empty
for stdin. Repeated stdin is read once. With multiple inputs, a symlinked body
target outside its named parent is refused unless --asset-root grants both
the target and that parent. Singleton input keeps its previous read policy.
No per-object options or resource deduplication is promised. Unsupported options are reported and either skipped
or refused; --extended-help lists every disposition.

Modern print rendering is the default. Use --emulation for the partial
wkhtmltopdf 0.12.6 profile. The --quirks alias is deprecated. Use --emulation.

Common accepted options: --page-size, --page-width, --page-height, --orientation,
  --margin-top/-bottom/-left/-right (-T/-B/-L/-R), --encoding, --title,
  --zoom, --dpi/-d, --quiet/-q, --enable-local-file-access, --disable-local-file-access.

--zoom takes a factor between 0.1 and 10 (default 1). It RE-LAYS OUT the
document rather than magnifying the finished page, so text rewraps and the
page count can change. The page furniture does not move with it.

--dpi takes a positive integer (1..4294967295). In modern mode it declares
intended-device density for CSS resolution queries, multiplied by zoom.
Without it, vector output has infinite resolution. CSS lengths, image samples
and PDF vector precision stay unchanged. Prefixed pixel-ratio queries and
legacy DPI mapping are not implemented; --emulation reports --dpi as unsupported.

--user-style-sheet <path> supplies one local UTF-8 user-origin body stylesheet.
The last value wins; an empty value clears it. Normal user rules yield to
author rules; important user rules outrank important author rules. URL/data/
stdin, user @page/@font-face and band styling are not supported. Existing
input/output safety refusals still apply, including to superseded paths.
Selected local CSS is required: unreadable, oversized or non-UTF-8 CSS stops
the job. Body, author CSS, user CSS and bands share one caller-input byte ceiling.
For a non-UTF-8 native filename use separate option/value tokens, not =VALUE.

Internal-link controls use the final --enable-internal-links or
--disable-internal-links choice in both modes. Enable resolves same-document
fragment links to destinations inside the output, and a target that cannot be
reached is counted in the links-not-created warning. Disable omits those sources
and counts nothing for them.
External-link controls use the final --enable-external-links or
--disable-external-links choice in both modes. Enable permits only supported
absolute HTTP(S)/mailto body URI annotations. Disable omits those annotations
while retaining visible content, layout and encountered link-validation diagnostics;
strict can still refuse them. Relative links to other documents and links in
headers or footers remain unavailable.
Quiet hides the final translation; overridden choices have no notice.
The emulation bundle's missing DPI/table members still report independently.

Ours, not wkhtmltopdf's:
  --strict   refuse unsupported flags/objects, incomplete mode bundles,
             or render warnings (CSS translated to something else, elements
             not drawn, band ink not drawn) with exit 2 before writing
             output. For CI.
  --stylesheet <path>   add author CSS; repeatable, in occurrence order.
  --asset-root <dir>    grant access within this directory and use it as the base for stdin.

With multiple inputs, --strict also refuses CLI header/footer diagnostics.
Single-input CLI header/footer desugaring notices are printed but are not
collected by strict; independent engine warnings can still refuse that job.
The multi-input work does not migrate that older notice-collection path.

Lengths take a unit: 10mm, 1cm, 1in, 72pt, 96px. A bare number means
millimetres, as wkhtmltopdf does. A px is 1/96in, so 96px is 72pt.

Local file access is DENIED by default for document resources.
--enable-local-file-access permits reads within each input file's directory.
Without a root, the last local access switch wins.
--asset-root grants access only inside the named directory regardless of order.
--enable-local-file-access cannot widen this grant. --disable-local-file-access
does not revoke it. To deny document reads from disk, omit --asset-root
and leave local file access disabled.
";

fn extended_help() -> String {
    let mut out = String::from(HELP);
    out.push_str(
        "\nEVERY RECOGNISED OPTION\n\
         =======================\n\
         Each option below is accepted by the parser. The right-hand column\n\
         is what this version actually does with it.\n\n",
    );
    for flag in flags::FLAGS {
        let short = flag
            .short
            .map_or_else(|| "    ".to_owned(), |letter| format!("-{letter}, "));
        let values = match flag.value {
            flags::Value::None => String::new(),
            flags::Value::One(name) => format!(" <{name}>"),
            flags::Value::Repeatable(name) => format!(" <{name}> (repeatable)"),
            flags::Value::Two(first, second) => format!(" <{first}> <{second}>"),
        };
        let spelling = format!("{short}{}{values}", flag.long);
        let disposition = match flag.disposition {
            flags::Disposition::Implemented => "implemented".to_owned(),
            flags::Disposition::Translated(difference)
            | flags::Disposition::FinalTranslation(difference) => {
                format!("accepted, but {difference}")
            }
            flags::Disposition::Unsupported => {
                "recognised, NOT implemented in this version".to_owned()
            }
            flags::Disposition::Refused(reason) => format!("refused: {reason}"),

            flags::Disposition::ModeDependent { modern, emulation } => {
                format!("without --emulation: {modern}; with --emulation: {emulation}")
            }
        };
        let _ = writeln!(out, "  {spelling:<46}{disposition}");
    }
    out
}

pub(crate) fn run<I: IntoIterator<Item = std::ffi::OsString>>(arguments: I) -> u8 {
    match execute(arguments) {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "sole-htmltopdf: {error}");
            error.code()
        }
    }
}

fn execute<I: IntoIterator<Item = std::ffi::OsString>>(arguments: I) -> Result<(), Error> {
    let (invocation, notices) = match invocation::read(arguments)? {
        Request::Help => {
            write_informational(HELP)?;
            return Ok(());
        }
        Request::ExtendedHelp => {
            write_informational(&extended_help())?;
            return Ok(());
        }
        Request::Version => {
            write_informational(VERSION)?;
            return Ok(());
        }
        Request::Render(invocation, notices) => (*invocation, notices),
    };

    refuse_output_alias(&invocation, &[])?;

    let strict_notice_details = notices
        .iter()
        .filter(|notice| unsupported_notice(notice))
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    let strict_needs_document_diagnostics = invocation.strict
        && !strict_notice_details.is_empty()
        && notices
            .iter()
            .filter(|notice| unsupported_notice(notice))
            .all(|notice| matches!(notice, Notice::BundleMemberMissing { .. }));
    if invocation.strict && !strict_needs_document_diagnostics {
        refuse_if_any(strict_notice_details.clone())?;
    }

    for notice in &notices {
        if strict_needs_document_diagnostics {
            continue;
        }

        if invocation.quiet
            && matches!(
                notice,
                Notice::Translated { .. } | Notice::CoverRenderedAsPage { .. }
            )
        {
            continue;
        }
        let _ = writeln!(std::io::stderr(), "sole-htmltopdf: {notice}");
    }

    let (inputs, asset_root) = if invocation.sources.is_many() {
        let root = canonical_asset_root(&invocation)?;
        (gather_inputs(&invocation)?, root)
    } else {
        let inputs = gather_inputs(&invocation)?;
        (inputs, canonical_asset_root(&invocation)?)
    };
    let host = NativeHost::new(
        source_directory(&invocation),
        asset_root.clone(),
        if matches!(invocation.local_grant, LocalGrant::SourceDirectory) {
            LocalFiles::Allowed
        } else {
            LocalFiles::Denied
        },
        selected_primary_paths(&inputs),
    );
    let PreparedRender {
        options,
        furniture_notices,
    } = options_for(&invocation, asset_root)?;
    let outcome = if invocation.sources.is_many() {
        sole_htmltopdf::render_documents(&inputs, options, &host)?
    } else {
        sole_htmltopdf::render(&inputs, options, &host)?
    };

    for warning in &outcome.warnings {
        let _ = writeln!(
            std::io::stderr(),
            "sole-htmltopdf: {}",
            stderr_warning(warning, invocation.sources.is_many())
        );
    }

    if invocation.strict {
        refuse_if_any(
            strict_notice_details
                .into_iter()
                .chain(if invocation.sources.is_many() {
                    furniture_notices
                } else {
                    Vec::new()
                })
                .chain(outcome.warnings.iter().map(|warning| {
                    let message = if invocation.sources.is_many() {
                        warning_message(warning)
                    } else {
                        warning.to_string()
                    };
                    format!("the document: {message}")
                })),
        )?;
    }

    write_after_final_identity_check(&invocation, &host, outcome.pdf.as_slice())
}

#[must_use]
fn unsupported_notice(notice: &Notice) -> bool {
    match notice {
        Notice::Unsupported { .. }
        | Notice::UnsupportedUserStylesheetForm { .. }
        | Notice::TocUnsupported
        | Notice::CoverSkipped { .. }
        | Notice::BundleMemberMissing { .. } => true,
        Notice::Translated { .. } | Notice::CoverRenderedAsPage { .. } => false,
    }
}

fn write_informational(text: &str) -> Result<(), Error> {
    let mut stdout = std::io::stdout();
    match writeln!(stdout, "{text}").and_then(|()| stdout.flush()) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(cause) => Err(Error::OutputUnwritable {
            path: "<stdout>".to_owned(),
            cause: cause.to_string(),
        }),
    }
}

#[must_use]
fn warning_message(warning: &sole_htmltopdf::Warning) -> String {
    if let sole_htmltopdf::Warning::Document { occurrence, inner } = warning {
        format!("in input #{occurrence}: {}", warning_message(inner))
    } else if let sole_htmltopdf::Warning::FurnitureDocument { band, inner } = warning {
        format!("in the {band} band's HTML: {}", warning_message(inner))
    } else if let sole_htmltopdf::Warning::FurnitureTemplate { band, notice } = warning {
        format!("{band} band: {}", crate::furniture::say(notice))
    } else {
        warning.to_string()
    }
}

#[must_use]
fn stderr_warning(warning: &sole_htmltopdf::Warning, complete_job: bool) -> String {
    let message =
        if complete_job || matches!(warning, sole_htmltopdf::Warning::FurnitureTemplate { .. }) {
            warning_message(warning)
        } else {
            warning.to_string()
        };
    if matches!(warning, sole_htmltopdf::Warning::FurnitureTemplate { .. }) {
        message
    } else {
        format!("warning: {message}")
    }
}

fn write_after_final_identity_check(
    invocation: &Invocation,
    host: &NativeHost,
    pdf: &[u8],
) -> Result<(), Error> {
    match &invocation.destination {
        Destination::Stdout => write_stdout(pdf),
        Destination::File(path) => {
            if let Some(error) = host.identity_error() {
                return Err(error);
            }

            let planned = destination::plan(path)?;
            match planned {
                destination::Plan::Replace { mode, .. } => {
                    write_atomically(path, pdf, mode, || {
                        let document_inputs = host.opened_inputs();
                        refuse_output_alias(invocation, &document_inputs)?;
                        if destination::plan(path)? == planned {
                            Ok(())
                        } else {
                            Err(Error::OutputUnwritable {
                                path: display_path(path),
                                cause: "the name changed while the PDF was rendered".to_owned(),
                            })
                        }
                    })
                }
                #[cfg(unix)]
                destination::Plan::WriteThrough { .. } => {
                    let document_inputs = host.opened_inputs();
                    refuse_output_alias(invocation, &document_inputs)?;
                    if destination::plan(path)? != planned {
                        return Err(Error::OutputUnwritable {
                            path: display_path(path),
                            cause: "the name changed while the PDF was rendered".to_owned(),
                        });
                    }
                    destination::write_through(path, pdf, planned)
                }
            }
        }
    }
}

fn refuse_output_alias(
    invocation: &Invocation,
    document_inputs: &[FileIdentity],
) -> Result<(), Error> {
    let Destination::File(output) = &invocation.destination else {
        return Ok(());
    };
    let output_identity = match FileIdentity::from_path(output) {
        Ok(identity) => identity,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(Error::PathIdentityUnreadable {
                path: output.clone(),
                cause: error.to_string(),
            });
        }
    };
    for input in &invocation.protected_inputs {
        let input_identity = match FileIdentity::from_path(input) {
            Ok(identity) => identity,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(Error::PathIdentityUnreadable {
                    path: input.clone(),
                    cause: error.to_string(),
                });
            }
        };
        if input_identity == output_identity {
            return Err(Error::OutputIsInput {
                path: output.clone(),
            });
        }
    }
    if document_inputs.contains(&output_identity) {
        return Err(Error::OutputIsInput {
            path: output.clone(),
        });
    }
    Ok(())
}

fn refuse_if_any<I: IntoIterator<Item = String>>(diagnostics: I) -> Result<(), Error> {
    let details: Vec<String> = diagnostics.into_iter().collect();
    if details.is_empty() {
        return Ok(());
    }
    Err(Error::StrictRefusal {
        count: details.len(),
        details: details.join("\n  "),
    })
}

fn apply_links(invocation: &Invocation, options: &mut sole_htmltopdf::RenderOptions) {
    options.external_links = invocation.external_links;
    options.internal_links = invocation.internal_links;
    options.bookmarks = invocation.bookmarks;
    options.bookmark_depth = invocation.bookmark_depth;
}

#[must_use = "prepared options and their diagnostics must reach the render/strict boundary"]
fn options_for(
    invocation: &Invocation,
    asset_root: Option<PathBuf>,
) -> Result<PreparedRender, Error> {
    let explicit_page =
        match (invocation.page_width, invocation.page_height) {
            (Some(width), Some(height)) => Some(PageSize::try_new(width, height).map_err(
                |_| Error::InvalidValue {
                    name: "--page-width",
                    value: format!("{width} x {height}"),
                    expected: "finite, positive page dimensions",
                },
            )?),
            (Some(_), None) | (None, Some(_)) => {
                return Err(Error::InvalidValue {
                    name: "--page-width/--page-height",
                    value: "only one of the two".to_owned(),
                    expected: "both dimensions, or neither",
                });
            }
            (None, None) => match &invocation.page_size {
                Some(name) => Some(PageSize::by_name(name).map_err(|_| Error::InvalidValue {
                    name: "--page-size",
                    value: name.clone(),
                    expected: "a known page size such as A4 or Letter",
                })?),
                None => None,
            },
        };
    let mut options = RenderOptions::document_defaults();
    if let Some(page) = explicit_page {
        options.set_page_size(page);
    }
    if let Some(orientation) = invocation.orientation {
        options.set_page_orientation(match orientation {
            Orientation::Portrait => sole_htmltopdf::PageOrientation::Portrait,
            Orientation::Landscape => sole_htmltopdf::PageOrientation::Landscape,
        });
    }
    options.mode = invocation.mode.clone();
    apply_margins(invocation, &mut options)?;
    options.title.clone_from(&invocation.title);
    options.colours = invocation.colours;
    options.output_colours = invocation.output_colours;

    options.device_dpi = invocation.device_dpi;
    if let Some(zoom) = invocation.zoom {
        options.zoom = zoom;
    }
    options.medium = invocation.medium;
    options.images = invocation.images;
    apply_links(invocation, &mut options);
    options.author_stylesheets = invocation
        .stylesheets
        .iter()
        .cloned()
        .map(sole_htmltopdf::StylesheetRef::Path)
        .collect();
    options.user_stylesheet = invocation
        .user_stylesheet
        .as_ref()
        .map(|path| sole_htmltopdf::StylesheetRef::Path(path.clone()));
    options.asset_root = asset_root;

    let clock = crate::furniture::now();
    let desugared = if invocation.sources.is_many() {
        crate::furniture::desugar_documents(&invocation.furniture, &clock)
    } else {
        let source_name = match &invocation.sources.first {
            Source::File(path) => Some(path.display().to_string()),
            Source::Stdin => None,
        };
        crate::furniture::desugar(&invocation.furniture, source_name.as_deref(), &clock)
    };

    for notice in &desugared.notices {
        let _ = writeln!(std::io::stderr(), "sole-htmltopdf: {notice}");
    }
    options.furniture = desugared.furniture;

    options
        .furniture_bindings
        .clone_from(&invocation.furniture.replacements);

    options.header_html = invocation
        .furniture
        .header_html
        .clone()
        .map(sole_htmltopdf::BandSource::Path);
    options.footer_html = invocation
        .furniture
        .footer_html
        .clone()
        .map(sole_htmltopdf::BandSource::Path);
    options.furniture_facts = desugared.facts;

    options.encoding =
        match &invocation.encoding {
            Some(name) => Some(sole_htmltopdf::Encoding::from_name(name).ok_or_else(|| {
                Error::InvalidValue {
                    name: "--encoding",
                    value: name.clone(),
                    expected: "utf-8, iso-8859-1 or windows-1252",
                }
            })?),
            None => None,
        };
    Ok(PreparedRender {
        options,
        furniture_notices: desugared.notices,
    })
}

fn apply_margins(invocation: &Invocation, options: &mut RenderOptions) -> Result<(), Error> {
    let side = |value: f32| {
        sole_htmltopdf::Length::try_new(value, "applying a page margin").map_err(Error::Render)
    };
    if let Some(value) = invocation.margins.top {
        options.set_page_margin_top(side(value)?);
    }
    if let Some(value) = invocation.margins.right {
        options.set_page_margin_right(side(value)?);
    }
    if let Some(value) = invocation.margins.bottom {
        options.set_page_margin_bottom(side(value)?);
    }
    if let Some(value) = invocation.margins.left {
        options.set_page_margin_left(side(value)?);
    }
    Ok(())
}

#[must_use]
fn selected_primary_paths(inputs: &[InputRef]) -> Vec<PathBuf> {
    inputs
        .iter()
        .filter_map(|input| {
            if let InputRef::Path(path) = input {
                Some(path.clone())
            } else {
                None
            }
        })
        .collect()
}

fn source_directory(invocation: &Invocation) -> Option<PathBuf> {
    let Source::File(path) = &invocation.sources.first else {
        return None;
    };
    path.parent().map(|parent| {
        if parent.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            parent.to_path_buf()
        }
    })
}

fn canonical_asset_root(invocation: &Invocation) -> Result<Option<PathBuf>, Error> {
    let LocalGrant::AssetRoot(root) = &invocation.local_grant else {
        return Ok(None);
    };
    let shown = root.display().to_string();
    let canonical = root
        .canonicalize()
        .map_err(|cause| Error::AssetRootUnreadable {
            path: shown.clone(),
            cause: cause.to_string(),
        })?;
    if !canonical.is_dir() {
        return Err(Error::AssetRootUnreadable {
            path: shown,
            cause: "not a directory".to_owned(),
        });
    }
    if let Some(source) = source_directory(invocation).filter(|_| !invocation.sources.is_many()) {
        let real_source =
            source
                .canonicalize()
                .map_err(|cause| Error::InputDirectoryUnreadable {
                    path: source.display().to_string(),
                    cause: cause.to_string(),
                })?;
        if !real_source.starts_with(&canonical) {
            return Err(Error::AssetRootMismatch {
                root: canonical.display().to_string(),
                input_directory: real_source.display().to_string(),
            });
        }
    }
    Ok(Some(canonical))
}

fn gather_inputs(invocation: &Invocation) -> Result<Vec<InputRef>, Error> {
    let limit = sole_htmltopdf::DEFAULT_MAX_INPUT_BYTES;
    let mut remaining_stdin = invocation
        .sources
        .iter()
        .filter(|source| matches!(source, Source::Stdin))
        .count();
    let mut stdin = Vec::new();
    if remaining_stdin != 0 {
        let read_ceiling = u64::try_from(limit.saturating_add(1)).unwrap_or(u64::MAX);
        std::io::stdin()
            .take(read_ceiling)
            .read_to_end(&mut stdin)
            .map_err(|cause| Error::InputUnreadable {
                path: "<stdin>".to_owned(),
                cause: cause.to_string(),
            })?;
        if !repeated_input_fits(stdin.len(), remaining_stdin, limit) {
            return Err(Error::InputUnreadable {
                path: "<stdin>".to_owned(),
                cause: if remaining_stdin == 1 {
                    format!("input exceeds the {limit}-byte limit")
                } else {
                    format!("repeated input exceeds the {limit}-byte limit")
                },
            });
        }
    }
    let mut inputs = Vec::new();
    for source in invocation.sources.iter() {
        match source {
            Source::File(path) => {
                inputs.push(InputRef::Path(path.clone()));
            }
            Source::Stdin => {
                remaining_stdin -= 1;
                let bytes = if remaining_stdin == 0 {
                    std::mem::take(&mut stdin)
                } else {
                    stdin.clone()
                };
                inputs.push(InputRef::Inline {
                    bytes,
                    origin: "<stdin>".to_owned(),
                });
            }
        }
    }
    Ok(inputs)
}

#[must_use]
fn repeated_input_fits(bytes: usize, occurrences: usize, limit: usize) -> bool {
    bytes
        .checked_mul(occurrences)
        .is_some_and(|total| total <= limit)
}

fn write_stdout(bytes: &[u8]) -> Result<(), Error> {
    let mut stdout = std::io::stdout();
    stdout
        .write_all(bytes)
        .and_then(|()| stdout.flush())
        .map_err(|cause| Error::OutputUnwritable {
            path: "<stdout>".to_owned(),
            cause: cause.to_string(),
        })
}

fn write_atomically<F>(
    path: &Path,
    bytes: &[u8],
    mode: Option<u32>,
    before_rename: F,
) -> Result<(), Error>
where
    F: FnOnce() -> Result<(), Error>,
{
    let unwritable = |cause: &dyn std::fmt::Display| Error::OutputUnwritable {
        path: display_path(path),
        cause: cause.to_string(),
    };

    let (temporary, mut file) =
        create_temporary_beside(path, mode).map_err(|cause| unwritable(&cause))?;
    if let Err(cause) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        return Err(cleanup_temporary(&temporary, unwritable(&cause)));
    }
    drop(file);
    if let Err(primary) = before_rename() {
        return Err(cleanup_temporary(&temporary, primary));
    }

    if let Err(cause) = std::fs::rename(&temporary, path) {
        return Err(cleanup_temporary(&temporary, unwritable(&cause)));
    }
    Ok(())
}

fn cleanup_temporary(temporary: &Path, primary: Error) -> Error {
    match std::fs::remove_file(temporary) {
        Ok(()) => primary,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => primary,
        Err(error) => Error::TemporaryCleanupFailed {
            path: display_path(temporary),
            primary: primary.to_string(),
            cleanup_cause: error.to_string(),
        },
    }
}

fn create_temporary_beside(path: &Path, mode: Option<u32>) -> std::io::Result<(PathBuf, File)> {
    let clock = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let start = u64::try_from(clock).unwrap_or(u64::MAX);
    create_temporary_beside_from(path, start, mode)
}

fn create_temporary_beside_from(
    path: &Path,
    start: u64,
    mode: Option<u32>,
) -> std::io::Result<(PathBuf, File)> {
    for offset in 0..128_u64 {
        let temporary = temporary_beside(path, start.wrapping_add(offset));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if let Some(bits) = mode {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(bits);
        }
        #[cfg(not(unix))]
        let _ = mode;
        match options.open(&temporary) {
            Ok(file) => return Ok((temporary, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not reserve an unused temporary output path",
    ))
}

fn temporary_beside(path: &Path, nonce: u64) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.{nonce:016x}.tmp", std::process::id()));
    path.with_file_name(name)
}

fn display_path(path: &Path) -> String {
    path.display().to_string()
}
