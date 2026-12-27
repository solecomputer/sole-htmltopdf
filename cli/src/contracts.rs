use std::path::PathBuf;

pub(crate) use crate::scalars::{parse_dpi, parse_orientation, parse_outline_depth, points, unit};

pub(crate) const STREAM: &str = "-";

pub(crate) const USER_STYLESHEET_TRANSLATION: &str = "uses at most one local UTF-8 user-origin sheet for body element rules \
     (last value wins; empty clears); no URL/data/stdin, user @page/@font-face \
     or band styling; selected local CSS is required and shares the caller-input byte ceiling; \
     existing input/output safety refusals still apply";

pub(crate) const EXTERNAL_LINKS_ENABLE: &str = "emits only supported absolute HTTP(S)/mailto body URI annotations; relative links to other documents and furniture links remain unavailable; same-document links follow the internal-link switches; validation diagnostics continue";
pub(crate) const INTERNAL_LINKS_ENABLE: &str = "resolves same-document fragment links to PDF destinations inside the output; a link whose target cannot be reached is counted in the links-not-created warning";
pub(crate) const INTERNAL_LINKS_DISABLE: &str = "omits same-document links and counts nothing for them; visible content and layout are unchanged";
pub(crate) const EXTERNAL_LINKS_DISABLE: &str = "omits URI annotations while retaining content, layout and link validation diagnostics; strict can still refuse those diagnostics";

pub(crate) const OUTLINE_DEPTH_CLAMP: &str = "the outline lists headings from h1 down to this level, and only the levels 1 to 6 exist; a depth below 1 is raised to 1 and one above 6 is lowered to 6";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExternalLinkSelection {
    #[default]
    Absent,
    Enabled,
    Disabled,
}
impl ExternalLinkSelection {
    #[must_use]
    pub(crate) fn output(self) -> sole_htmltopdf::ExternalLinks {
        match self {
            Self::Absent | Self::Enabled => sole_htmltopdf::ExternalLinks::Enabled,
            Self::Disabled => sole_htmltopdf::ExternalLinks::Disabled,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InternalLinkSelection {
    #[default]
    Absent,
    Enabled,
    Disabled,
}

impl InternalLinkSelection {
    #[must_use]
    pub(crate) fn output(self) -> sole_htmltopdf::InternalLinks {
        match self {
            Self::Absent | Self::Enabled => sole_htmltopdf::InternalLinks::Enabled,
            Self::Disabled => sole_htmltopdf::InternalLinks::Disabled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UserStylesheetForm {
    Stdin,
    Data,
    Url,
    FileUrl,
}

impl std::fmt::Display for UserStylesheetForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Stdin => "stylesheet stdin (-)",
            Self::Data => "data URL",
            Self::Url => "URL",
            Self::FileUrl => "file URL",
        })
    }
}

#[derive(Debug)]
pub(crate) enum UserStylesheetSelection {
    Absent,
    Cleared,
    Local(PathBuf),
    Unsupported(UserStylesheetForm),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) enum Source {
    Stdin,
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sources {
    pub(crate) first: Source,
    pub(crate) rest: Vec<Source>,
}

impl Sources {
    #[must_use = "iterate the selected source occurrences in order"]
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Source> {
        std::iter::once(&self.first).chain(self.rest.iter())
    }

    #[must_use]
    pub(crate) fn is_many(&self) -> bool {
        !self.rest.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) enum Destination {
    Stdout,
    File(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Orientation {
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LocalGrant {
    Denied,
    SourceDirectory,
    AssetRoot(PathBuf),
}

#[allow(
    clippy::struct_excessive_bools,
    reason = "one field per command-line switch; grouping would invent categories the grammar does not have"
)]
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub(crate) struct Invocation {
    pub(crate) furniture: crate::furniture::Raw,
    pub(crate) sources: Sources,
    pub(crate) destination: Destination,

    pub(crate) protected_inputs: Vec<PathBuf>,
    pub(crate) local_grant: LocalGrant,
    pub(crate) stylesheets: Vec<PathBuf>,
    pub(crate) user_stylesheet: Option<PathBuf>,

    pub(crate) page_size: Option<String>,

    pub(crate) orientation: Option<Orientation>,

    pub(crate) page_width: Option<f32>,
    pub(crate) page_height: Option<f32>,

    pub(crate) margins: Margins,

    pub(crate) encoding: Option<String>,

    pub(crate) title: Option<String>,

    pub(crate) colours: sole_htmltopdf::Colours,
    pub(crate) output_colours: sole_htmltopdf::OutputColours,

    pub(crate) zoom: Option<sole_htmltopdf::Zoom>,

    pub(crate) device_dpi: Option<sole_htmltopdf::DeviceDpi>,

    pub(crate) medium: sole_htmltopdf::Medium,

    pub(crate) images: sole_htmltopdf::Images,
    pub(crate) external_links: sole_htmltopdf::ExternalLinks,
    pub(crate) internal_links: sole_htmltopdf::InternalLinks,

    pub(crate) bookmarks: sole_htmltopdf::BookmarkChoice,

    pub(crate) bookmark_depth: sole_htmltopdf::BookmarkDepth,

    pub(crate) mode: sole_htmltopdf::RenderMode,

    pub(crate) quiet: bool,

    pub(crate) strict: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Margins {
    pub(crate) top: Option<f32>,
    pub(crate) bottom: Option<f32>,
    pub(crate) left: Option<f32>,
    pub(crate) right: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub(crate) enum Notice {
    Translated {
        flag: &'static str,
        difference: &'static str,
    },

    Unsupported {
        flag: &'static str,
    },

    UnsupportedUserStylesheetForm {
        form: UserStylesheetForm,
    },

    TocUnsupported,

    CoverRenderedAsPage {
        path: String,
    },

    CoverSkipped {
        path: String,
    },

    BundleMemberMissing {
        member: &'static str,
    },
}

impl std::fmt::Display for Notice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Translated { flag, difference } => {
                write!(formatter, "{flag} is accepted but {difference}")
            }
            Self::Unsupported { flag } => write!(
                formatter,
                "{flag} is recognised but not implemented in this version; \
                 it was ignored and the document was rendered without it"
            ),
            Self::UnsupportedUserStylesheetForm { form } => write!(
                formatter,
                "--user-style-sheet {form} is not supported; pass a local UTF-8 \
                 path instead (use ./ for a literal reserved-looking name); \
                 this stylesheet was ignored"
            ),
            Self::TocUnsupported => write!(
                formatter,
                "toc is recognised but this version has no table of contents; \
                 it was skipped and the document was rendered without it"
            ),
            Self::CoverRenderedAsPage { path } => write!(
                formatter,
                "cover {path} was rendered as an ordinary page: this version \
                 has no separate cover"
            ),
            Self::CoverSkipped { path } => write!(
                formatter,
                "cover {path} was NOT rendered: this version has no separate \
                 cover, and the document was rendered without it"
            ),
            Self::BundleMemberMissing { member } => write!(
                formatter,
                "--emulation: {member} is part of the wkhtmltopdf 0.12.6 bundle \
                 but is not implemented in this version; it was not applied"
            ),
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub(crate) enum Error {
    #[error(
        "usage: sole-htmltopdf <input> <output>\n  \
         <input>   file path, or - for stdin\n  \
         <output>  file path, or - for stdout"
    )]
    Usage,

    #[error("unknown option {name:?}")]
    UnknownOption { name: String },

    #[error("{name} needs {arity} value(s) and did not get them")]
    MissingValue { name: String, arity: usize },

    #[error("{name} does not take a value")]
    UnexpectedValue { name: String },

    #[error("an option token is not valid Unicode: {value:?}; use a separate path value")]
    InvalidOptionEncoding { value: String },

    #[error("{name} does not accept {value:?}; expected {expected}")]
    InvalidValue {
        name: &'static str,
        value: String,
        expected: &'static str,
    },

    #[error("{name} cannot be honoured: {reason}")]
    RefusedOption {
        name: &'static str,
        reason: &'static str,
    },

    #[error("refusing output path {path:?}: it is also an input path; nothing was written")]
    OutputIsInput { path: PathBuf },

    #[error("cannot verify whether {path:?} aliases the output: {cause}; nothing was written")]
    PathIdentityUnreadable { path: PathBuf, cause: String },

    #[error(
        "network input is not available in this version: {url}\n  \
         this build renders local files and stdin only"
    )]
    NetworkInput { url: String },

    #[error("internal: {name} is declared implemented but was not applied")]
    UnhandledImplementedFlag { name: &'static str },

    #[error("strict mode refused {count} loss report(s):\n  {details}")]
    StrictRefusal { count: usize, details: String },

    #[error("cannot read input {path}: {cause}")]
    InputUnreadable { path: String, cause: String },

    #[error("cannot use asset root {path}: {cause}")]
    AssetRootUnreadable { path: String, cause: String },

    #[error("--asset-root {root} does not contain the input directory {input_directory}")]
    AssetRootMismatch {
        root: String,
        input_directory: String,
    },

    #[error("cannot resolve input directory {path} for --asset-root confinement: {cause}")]
    InputDirectoryUnreadable { path: String, cause: String },

    #[error("cannot write output {path}: {cause}")]
    OutputUnwritable { path: String, cause: String },

    #[error("{primary}; additionally could not remove temporary output {path}: {cleanup_cause}")]
    TemporaryCleanupFailed {
        path: String,
        primary: String,
        cleanup_cause: String,
    },

    #[error("render failed: {0}")]
    Render(#[from] sole_htmltopdf::Error),
}

impl Error {
    pub(crate) const fn code(&self) -> u8 {
        match self {
            Self::Usage
            | Self::UnknownOption { .. }
            | Self::MissingValue { .. }
            | Self::UnexpectedValue { .. }
            | Self::InvalidOptionEncoding { .. }
            | Self::InvalidValue { .. }
            | Self::RefusedOption { .. }
            | Self::OutputIsInput { .. }
            | Self::StrictRefusal { .. }
            | Self::AssetRootMismatch { .. } => 2,

            Self::InputUnreadable { .. }
            | Self::InputDirectoryUnreadable { .. }
            | Self::AssetRootUnreadable { .. }
            | Self::OutputUnwritable { .. }
            | Self::PathIdentityUnreadable { .. }
            | Self::TemporaryCleanupFailed { .. }
            | Self::NetworkInput { .. }
            | Self::UnhandledImplementedFlag { .. }
            | Self::Render(_) => 1,
        }
    }
}

pub(crate) enum Request {
    Help,

    ExtendedHelp,
    Version,
    Render(Box<Invocation>, Vec<Notice>),
}

#[derive(Debug)]
pub(crate) struct EndpointSelection {
    pub(crate) sources: Sources,
    pub(crate) destination: Destination,
    pub(crate) notices: Vec<Notice>,
    pub(crate) input_paths: Vec<PathBuf>,
}
