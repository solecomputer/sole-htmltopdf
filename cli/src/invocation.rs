use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use crate::contracts::{
    Destination, EXTERNAL_LINKS_DISABLE, EXTERNAL_LINKS_ENABLE, EndpointSelection, Error,
    ExternalLinkSelection, INTERNAL_LINKS_DISABLE, INTERNAL_LINKS_ENABLE, InternalLinkSelection,
    Invocation, LocalGrant, Margins, Notice, OUTLINE_DEPTH_CLAMP, Orientation, Request, STREAM,
    USER_STYLESHEET_TRANSLATION, UserStylesheetForm, UserStylesheetSelection, parse_dpi,
    parse_orientation, parse_outline_depth, points, unit,
};
use crate::flags::{self, Disposition, Value};

pub(crate) fn read<I: IntoIterator<Item = OsString>>(arguments: I) -> Result<Request, Error> {
    let argv: Vec<OsString> = arguments.into_iter().collect();
    let mut settings = Settings::default();
    let mut notices: Vec<Notice> = Vec::new();

    let mut deferred: Vec<(&'static str, &'static str, &'static str)> = Vec::new();
    let mut positional: Vec<OsString> = Vec::new();
    let mut index = 0;
    let mut options_ended = false;

    while let Some(argument) = argv.get(index) {
        index += 1;
        let Some(text) = option_text(argument, options_ended, &mut positional)? else {
            continue;
        };

        if options_ended || !text.starts_with('-') || text == STREAM {
            positional.push(argument.clone());
            continue;
        }

        if text == "--" {
            options_ended = true;
            continue;
        }

        let matched: Vec<(&flags::Flag, Vec<OsString>)> = if text.starts_with("--") {
            let (name, inline) = match text.split_once('=') {
                Some((name, value)) => (name.to_owned(), Some(OsString::from(value))),
                None => (text.clone(), None),
            };
            let Some(flag) = flags::by_long(&name) else {
                return Err(Error::UnknownOption { name });
            };
            let values = take_values(flag.value, inline, &argv, &mut index, &name)?;
            vec![(flag, values)]
        } else {
            let mut collected = Vec::new();
            for letter in text.chars().skip(1) {
                let Some(flag) = flags::by_short(letter) else {
                    return Err(Error::UnknownOption {
                        name: format!("-{letter}"),
                    });
                };
                let values = take_values(flag.value, None, &argv, &mut index, flag.long)?;
                collected.push((flag, values));
            }
            collected
        };

        for (flag, values) in matched {
            match flag.long {
                "--help" => return Ok(Request::Help),

                "--extended-help" => return Ok(Request::ExtendedHelp),
                "--version" => return Ok(Request::Version),
                _ => {}
            }
            record_input_paths(flag.long, &values, &mut settings.input_paths);
            match flag.disposition {
                Disposition::Implemented => apply(flag.long, &values, &mut settings)?,
                Disposition::Translated(difference) => {
                    apply(flag.long, &values, &mut settings)?;

                    if flag.long != "--user-style-sheet" {
                        notices.push(Notice::Translated {
                            flag: flag.long,
                            difference,
                        });
                    }
                }

                Disposition::Unsupported => notices.push(Notice::Unsupported { flag: flag.long }),

                Disposition::ModeDependent { modern, emulation } => {
                    apply(flag.long, &values, &mut settings)?;
                    deferred.push((flag.long, modern, emulation));
                }
                Disposition::FinalTranslation(_) => {
                    apply(flag.long, &values, &mut settings)?;
                }
                Disposition::Refused(reason) => {
                    return Err(Error::RefusedOption {
                        name: flag.long,
                        reason,
                    });
                }
            }
        }
    }

    finish(settings, deferred, positional, notices)
}

fn finish(
    mut settings: Settings,
    deferred: Vec<(&'static str, &'static str, &'static str)>,
    positional: Vec<OsString>,
    mut notices: Vec<Notice>,
) -> Result<Request, Error> {
    let EndpointSelection {
        sources,
        destination,
        notices: positional_notices,
        input_paths: mut protected_inputs,
    } = crate::endpoints::resolve(positional)?;
    notices.extend(positional_notices);
    protected_inputs.append(&mut settings.input_paths);

    if let Destination::File(output) = &destination {
        let conflicts = protected_inputs
            .iter()
            .any(|input| input.as_os_str() == output.as_os_str());
        if conflicts {
            return Err(Error::OutputIsInput {
                path: output.clone(),
            });
        }
    }

    let mode = resolve_mode(&settings, deferred, &mut notices);
    if let Some(notice) = external_link_notice(settings.external_links) {
        notices.push(notice);
    }
    if let Some(notice) = internal_link_notice(settings.internal_links) {
        notices.push(notice);
    }

    let device_dpi = if settings.emulation {
        None
    } else {
        settings.raw_dpi.as_deref().map(parse_dpi).transpose()?
    };
    let bookmark_depth = outline_depth(settings.raw_outline_depth.as_deref(), &mut notices)?;
    let user_stylesheet = match resolve_user_stylesheet(settings.raw_user_stylesheet.take()) {
        UserStylesheetSelection::Absent => None,
        UserStylesheetSelection::Cleared => {
            notices.push(Notice::Translated {
                flag: "--user-style-sheet",
                difference: USER_STYLESHEET_TRANSLATION,
            });
            None
        }
        UserStylesheetSelection::Local(path) => {
            notices.push(Notice::Translated {
                flag: "--user-style-sheet",
                difference: USER_STYLESHEET_TRANSLATION,
            });
            Some(path)
        }
        UserStylesheetSelection::Unsupported(form) => {
            notices.push(Notice::UnsupportedUserStylesheetForm { form });
            None
        }
    };
    let (local_grant, notice) = settings.local_access.resolve(settings.asset_root);
    notices.extend(notice);
    Ok(Request::Render(
        Box::new(Invocation {
            sources,
            destination,
            protected_inputs,
            local_grant,
            stylesheets: settings.stylesheets,
            user_stylesheet,
            page_size: settings.page_size,
            orientation: settings.orientation,
            page_width: settings.page_width,
            page_height: settings.page_height,
            margins: settings.margins,
            encoding: settings.encoding,
            title: settings.title,
            quiet: settings.quiet,
            strict: settings.strict,
            colours: settings.colours,
            output_colours: settings.output_colours,
            zoom: settings.zoom,
            device_dpi,
            medium: settings.medium.unwrap_or_default(),
            images: settings.images,
            external_links: settings.external_links.output(),
            internal_links: settings.internal_links.output(),
            bookmarks: settings.bookmarks,
            bookmark_depth,
            furniture: settings.furniture,
            mode,
        }),
        notices,
    ))
}

#[must_use]
fn resolve_user_stylesheet(raw: Option<OsString>) -> UserStylesheetSelection {
    let Some(raw) = raw else {
        return UserStylesheetSelection::Absent;
    };
    if raw.is_empty() {
        return UserStylesheetSelection::Cleared;
    }
    let bytes = raw.as_os_str().as_encoded_bytes();
    if bytes == b"-" {
        return UserStylesheetSelection::Unsupported(UserStylesheetForm::Stdin);
    }
    let drive = matches!(bytes.get(..3), Some([letter, b':', b'/' | b'\\']) if letter.is_ascii_alphabetic());
    if cfg!(windows) && drive {
        return UserStylesheetSelection::Local(PathBuf::from(raw));
    }
    if bytes
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"data:"))
    {
        return UserStylesheetSelection::Unsupported(UserStylesheetForm::Data);
    }
    let scheme = bytes
        .iter()
        .position(|byte| *byte == b':')
        .and_then(|colon| {
            let name = bytes.get(..colon)?;
            let tail = bytes.get(colon..)?;
            let valid = name.first().is_some_and(u8::is_ascii_alphabetic)
                && name.iter().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(*byte, b'+' | b'-' | b'.')
                });
            (valid && tail.starts_with(b"://")).then_some(name)
        });
    if let Some(name) = scheme {
        let form = if name.eq_ignore_ascii_case(b"file") {
            UserStylesheetForm::FileUrl
        } else {
            UserStylesheetForm::Url
        };
        return UserStylesheetSelection::Unsupported(form);
    }
    UserStylesheetSelection::Local(PathBuf::from(raw))
}

fn option_text(
    argument: &OsString,
    options_ended: bool,
    positional: &mut Vec<OsString>,
) -> Result<Option<String>, Error> {
    if let Some(text) = argument.to_str() {
        return Ok(Some(text.to_owned()));
    }
    if !options_ended && argument.as_encoded_bytes().starts_with(b"-") {
        return Err(Error::InvalidOptionEncoding {
            value: argument.to_string_lossy().into_owned(),
        });
    }
    positional.push(argument.clone());
    Ok(None)
}

fn take_values(
    value: Value,
    inline: Option<OsString>,
    argv: &[OsString],
    index: &mut usize,
    name: &str,
) -> Result<Vec<OsString>, Error> {
    let arity = value.arity();
    let mut values = Vec::with_capacity(arity);
    if let Some(inline) = inline {
        if arity == 0 {
            return Err(Error::UnexpectedValue {
                name: name.to_owned(),
            });
        }
        values.push(inline);
    }
    while values.len() < arity {
        let Some(next) = argv.get(*index) else {
            return Err(Error::MissingValue {
                name: name.to_owned(),
                arity,
            });
        };
        *index += 1;
        values.push(next.clone());
    }
    Ok(values)
}

#[derive(Debug, Default, Clone, Copy)]
enum LocalAccess {
    #[default]
    Absent,
    Enabled,
    Disabled,
}

impl LocalAccess {
    #[must_use]
    fn resolve(self, root: Option<PathBuf>) -> (LocalGrant, Option<Notice>) {
        let disable = |difference| {
            Some(Notice::Translated {
                flag: "--disable-local-file-access",
                difference,
            })
        };
        match (root, self) {
            (Some(path), choice) => {
                let notice = match choice {
                    Self::Absent => None,
                    Self::Enabled => Some(Notice::Translated {
                        flag: "--enable-local-file-access",
                        difference: "--asset-root is the sole document confinement grant, so broad local access adds nothing",
                    }),
                    Self::Disabled => disable(
                        "--asset-root still permits document resource reads inside its directory. Omit --asset-root to deny those reads",
                    ),
                };
                (LocalGrant::AssetRoot(path), notice)
            }
            (None, Self::Absent) => (LocalGrant::Denied, None),
            (None, Self::Enabled) => (LocalGrant::SourceDirectory, None),
            (None, Self::Disabled) => (
                LocalGrant::Denied,
                disable(
                    "document resource reads from disk are disabled, which is also the default",
                ),
            ),
        }
    }
}

#[allow(
    clippy::struct_excessive_bools,
    reason = "one field per command-line switch; grouping would invent categories the grammar does not have"
)]
#[derive(Debug, Default)]
struct Settings {
    input_paths: Vec<PathBuf>,
    local_access: LocalAccess,
    stylesheets: Vec<PathBuf>,
    raw_user_stylesheet: Option<OsString>,
    asset_root: Option<PathBuf>,

    emulation: bool,

    smart_shrinking: Option<sole_htmltopdf::SmartShrinking>,
    page_size: Option<String>,
    orientation: Option<Orientation>,
    page_width: Option<f32>,
    page_height: Option<f32>,
    margins: Margins,
    encoding: Option<String>,
    title: Option<String>,
    quiet: bool,
    strict: bool,

    colours: sole_htmltopdf::Colours,
    output_colours: sole_htmltopdf::OutputColours,

    zoom: Option<sole_htmltopdf::Zoom>,
    raw_dpi: Option<OsString>,

    medium: Option<sole_htmltopdf::Medium>,
    images: sole_htmltopdf::Images,
    external_links: ExternalLinkSelection,
    internal_links: InternalLinkSelection,

    bookmarks: sole_htmltopdf::BookmarkChoice,

    raw_outline_depth: Option<OsString>,

    furniture: crate::furniture::Raw,
}

const INPUT_FILE_FLAGS: &[(&str, usize)] = &[
    ("--radiobutton-checked-svg", 0),
    ("--stylesheet", 0),
    ("--cookie-jar", 0),
    ("--allow", 0),
    ("--checkbox-checked-svg", 0),
    ("--checkbox-svg", 0),
    ("--post-file", 1),
    ("--radiobutton-svg", 0),
    ("--ssl-crt-path", 0),
    ("--ssl-key-path", 0),
    ("--user-style-sheet", 0),
    ("--footer-html", 0),
    ("--header-html", 0),
    ("--xsl-style-sheet", 0),
];

fn record_input_paths(long: &'static str, values: &[OsString], inputs: &mut Vec<PathBuf>) {
    let index = INPUT_FILE_FLAGS
        .iter()
        .find_map(|(flag, position)| (*flag == long).then_some(*position));
    if let Some(path) = index.and_then(|position| values.get(position)) {
        inputs.push(PathBuf::from(path));
    }
}

fn resolve_mode(
    settings: &Settings,
    deferred: Vec<(&'static str, &'static str, &'static str)>,
    notices: &mut Vec<Notice>,
) -> sole_htmltopdf::RenderMode {
    let mode = if settings.emulation {
        let mut bundle = sole_htmltopdf::Bundle::wkhtmltopdf_0_12_6();
        if let Some(choice) = settings.smart_shrinking {
            bundle = bundle.with_smart_shrinking(choice);
        }

        for member in sole_htmltopdf::Bundle::unimplemented_members() {
            notices.push(Notice::BundleMemberMissing { member });
        }
        sole_htmltopdf::RenderMode::Wkhtmltopdf0126(bundle)
    } else {
        sole_htmltopdf::RenderMode::Modern
    };
    for (flag, modern, emulation) in deferred {
        if settings.emulation && flag == "--dpi" {
            notices.push(Notice::Unsupported { flag });
            continue;
        }
        notices.push(Notice::Translated {
            flag,
            difference: if settings.emulation {
                emulation
            } else {
                modern
            },
        });
    }
    mode
}

#[must_use]
fn external_link_notice(choice: ExternalLinkSelection) -> Option<Notice> {
    let (flag, difference) = match choice {
        ExternalLinkSelection::Absent => return None,
        ExternalLinkSelection::Enabled => ("--enable-external-links", EXTERNAL_LINKS_ENABLE),
        ExternalLinkSelection::Disabled => ("--disable-external-links", EXTERNAL_LINKS_DISABLE),
    };
    Some(Notice::Translated { flag, difference })
}

#[must_use]
fn internal_link_notice(choice: InternalLinkSelection) -> Option<Notice> {
    let (flag, difference) = match choice {
        InternalLinkSelection::Absent => return None,
        InternalLinkSelection::Enabled => ("--enable-internal-links", INTERNAL_LINKS_ENABLE),
        InternalLinkSelection::Disabled => ("--disable-internal-links", INTERNAL_LINKS_DISABLE),
    };
    Some(Notice::Translated { flag, difference })
}

#[must_use = "an invalid outline depth must be reported"]
fn outline_depth(
    raw: Option<&OsStr>,
    notices: &mut Vec<Notice>,
) -> Result<sole_htmltopdf::BookmarkDepth, Error> {
    let Some(raw) = raw else {
        return Ok(sole_htmltopdf::BookmarkDepth::default());
    };
    let (depth, clamped) = parse_outline_depth(raw)?;
    if clamped {
        notices.push(Notice::Translated {
            flag: "--outline-depth",
            difference: OUTLINE_DEPTH_CLAMP,
        });
    }
    Ok(depth)
}

fn apply(long: &'static str, values: &[OsString], settings: &mut Settings) -> Result<(), Error> {
    if let Some(result) = apply_path_input(long, values, settings) {
        return result;
    }
    let first = || {
        values
            .first()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    match long {
        "--emulation" => settings.emulation = true,
        "--dpi" => {
            settings.raw_dpi = values.first().cloned();
        }

        "--enable-smart-shrinking" => {
            settings.smart_shrinking = Some(sole_htmltopdf::SmartShrinking::On);
        }
        "--disable-smart-shrinking" => {
            settings.smart_shrinking = Some(sole_htmltopdf::SmartShrinking::Off);
        }
        "--page-size" => settings.page_size = Some(first()),
        "--page-width" => settings.page_width = Some(unit(&first(), long)?),
        "--page-height" => settings.page_height = Some(unit(&first(), long)?),
        "--orientation" => settings.orientation = Some(parse_orientation(first(), long)?),
        "--margin-top" => settings.margins.top = Some(unit(&first(), long)?),
        "--margin-bottom" => settings.margins.bottom = Some(unit(&first(), long)?),
        "--margin-left" => settings.margins.left = Some(unit(&first(), long)?),
        "--margin-right" => settings.margins.right = Some(unit(&first(), long)?),
        "--encoding" => settings.encoding = Some(first()),
        "--title" => settings.title = Some(first()),
        "--quiet" => settings.quiet = true,
        "--strict" => settings.strict = true,
        "--enable-local-file-access" => settings.local_access = LocalAccess::Enabled,
        "--disable-local-file-access" => settings.local_access = LocalAccess::Disabled,

        "--print-media-type" => settings.medium = Some(sole_htmltopdf::Medium::Print),
        "--no-print-media-type" => settings.medium = Some(sole_htmltopdf::Medium::Screen),

        "--zoom" => {
            let text = first();
            let not_a_number = || Error::InvalidValue {
                name: long,
                value: text.clone(),
                expected: "a number, such as 1.5",
            };
            let out_of_bound = || Error::InvalidValue {
                name: long,
                value: text.clone(),
                expected: "a factor between 0.1 and 10",
            };
            let factor: f32 = text.parse().map_err(|_| not_a_number())?;
            settings.zoom =
                Some(sole_htmltopdf::Zoom::try_new(factor).map_err(|_| out_of_bound())?);
        }
        "--grayscale" => settings.output_colours = sole_htmltopdf::OutputColours::Grayscale,
        "--background" => settings.colours = sole_htmltopdf::Colours::On,
        "--no-background" => settings.colours = sole_htmltopdf::Colours::Off,

        "--header-left" => settings.furniture.header[0] = Some(first()),
        "--header-center" => settings.furniture.header[1] = Some(first()),
        "--header-right" => settings.furniture.header[2] = Some(first()),
        "--footer-left" => settings.furniture.footer[0] = Some(first()),
        "--footer-center" => settings.furniture.footer[1] = Some(first()),
        "--footer-right" => settings.furniture.footer[2] = Some(first()),
        "--header-spacing" => settings.furniture.header_spacing = Some(unit(&first(), long)?),
        "--footer-spacing" => settings.furniture.footer_spacing = Some(unit(&first(), long)?),
        "--header-line" => settings.furniture.header_line = Some(true),
        "--no-header-line" => settings.furniture.header_line = Some(false),
        "--footer-line" => settings.furniture.footer_line = Some(true),
        "--no-footer-line" => settings.furniture.footer_line = Some(false),
        "--header-font-name" => settings.furniture.header_font_name = Some(first()),
        "--footer-font-name" => settings.furniture.footer_font_name = Some(first()),

        "--header-font-size" => {
            settings.furniture.header_font_size = Some(points(&first(), long)?);
        }
        "--footer-font-size" => {
            settings.furniture.footer_font_size = Some(points(&first(), long)?);
        }
        "--replace" => {
            let name = first();
            let value = values
                .get(1)
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_default();
            settings.furniture.replacements.push((name, value));
        }
        "--enable-external-links" => settings.external_links = ExternalLinkSelection::Enabled,
        "--disable-external-links" => settings.external_links = ExternalLinkSelection::Disabled,
        "--enable-internal-links" => settings.internal_links = InternalLinkSelection::Enabled,
        "--disable-internal-links" => settings.internal_links = InternalLinkSelection::Disabled,
        "--outline" => settings.bookmarks = sole_htmltopdf::BookmarkChoice::Enabled,
        "--no-outline" => settings.bookmarks = sole_htmltopdf::BookmarkChoice::Disabled,

        "--outline-depth" => settings.raw_outline_depth = values.first().cloned(),

        "--images" => settings.images = sole_htmltopdf::Images::On,
        "--no-images" => settings.images = sole_htmltopdf::Images::Off,
        "--help" | "--extended-help" | "--version" => {}
        _ => {
            return Err(Error::UnhandledImplementedFlag { name: long });
        }
    }
    Ok(())
}

fn apply_path_input(
    long: &'static str,
    values: &[OsString],
    settings: &mut Settings,
) -> Option<Result<(), Error>> {
    let path = || PathBuf::from(values.first().cloned().unwrap_or_default());
    match long {
        "--user-style-sheet" => {
            settings.raw_user_stylesheet = values.first().cloned();
            Some(Ok(()))
        }
        "--stylesheet" => {
            let path = path();
            if path.as_os_str() == STREAM {
                return Some(Err(Error::InvalidValue {
                    name: long,
                    value: STREAM.to_owned(),
                    expected: "a stylesheet path (stdin is only an HTML input)",
                }));
            }
            settings.stylesheets.push(path);
            Some(Ok(()))
        }
        "--asset-root" => {
            let path = path();
            if path.as_os_str() == STREAM {
                return Some(Err(Error::InvalidValue {
                    name: long,
                    value: STREAM.to_owned(),
                    expected: "a directory path",
                }));
            }
            if settings.asset_root.is_some() {
                return Some(Err(Error::InvalidValue {
                    name: long,
                    value: path.display().to_string(),
                    expected: "at most one asset root",
                }));
            }
            settings.asset_root = Some(path);
            Some(Ok(()))
        }
        "--header-html" => {
            settings.furniture.header_html = Some(path());
            Some(Ok(()))
        }
        "--footer-html" => {
            settings.furniture.footer_html = Some(path());
            Some(Ok(()))
        }
        _ => None,
    }
}
