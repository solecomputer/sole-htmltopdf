use crate::contracts::{Destination, EndpointSelection, Error, Notice, STREAM, Source, Sources};
use std::ffi::OsString;
use std::path::PathBuf;

enum Object {
    Page { path: OsString, named: bool },
    Cover { path: OsString },
    Toc,
}

fn objects(positional: Vec<OsString>) -> Vec<Object> {
    let mut out: Vec<Object> = Vec::new();
    let mut iterator = positional.into_iter();
    while let Some(token) = iterator.next() {
        match token.to_string_lossy().as_ref() {
            "page" => {
                if let Some(path) = iterator.next() {
                    out.push(Object::Page { path, named: true });
                }
            }
            "cover" => {
                if let Some(path) = iterator.next() {
                    out.push(Object::Cover { path });
                }
            }
            "toc" => out.push(Object::Toc),
            _ => out.push(Object::Page {
                path: token,
                named: false,
            }),
        }
    }
    out
}

#[must_use = "invalid endpoint selections must be reported"]
pub(crate) fn resolve(positional: Vec<OsString>) -> Result<EndpointSelection, Error> {
    let mut objects = objects(positional);

    let Some(Object::Page {
        path: output,
        named: false,
    }) = objects.pop()
    else {
        return Err(Error::Usage);
    };

    let mut notices: Vec<Notice> = Vec::new();
    let mut pages: Vec<OsString> = Vec::new();
    let mut covers: Vec<OsString> = Vec::new();
    let mut toc_requested = false;
    for object in objects {
        match object {
            Object::Toc => toc_requested = true,
            Object::Cover { path } => covers.push(path),
            Object::Page { path, .. } => pages.push(path),
        }
    }
    let input_paths: Vec<PathBuf> = pages
        .iter()
        .chain(covers.iter())
        .filter(|path| path.as_os_str() != STREAM)
        .map(|path| PathBuf::from(strip_file_scheme(path)))
        .collect();

    let selected = if pages.is_empty() {
        let mut covers_iter = covers.into_iter();
        let cover = covers_iter.next().ok_or(Error::Usage)?;
        notices.push(Notice::CoverRenderedAsPage {
            path: cover.to_string_lossy().into_owned(),
        });
        covers = covers_iter.collect();
        vec![cover]
    } else {
        pages
    };
    if selected.len() > 1 {
        notices.push(Notice::Translated {
            flag: "multiple ordinary inputs",
            difference: "each starts fresh pages in caller order with shared global options; per-object options, covers and TOC remain unsupported",
        });
    }

    if toc_requested {
        notices.push(Notice::TocUnsupported);
    }
    for cover in &covers {
        notices.push(Notice::CoverSkipped {
            path: cover.to_string_lossy().into_owned(),
        });
    }

    let mut sources = Vec::with_capacity(selected.len());
    for input in selected {
        let shown = input.to_string_lossy();
        if is_network_input(&shown) {
            return Err(Error::NetworkInput {
                url: shown.into_owned(),
            });
        }
        sources.push(if input.as_os_str() == STREAM {
            Source::Stdin
        } else {
            Source::File(PathBuf::from(strip_file_scheme(&input)))
        });
    }
    let mut sources = sources.into_iter();
    let sources = Sources {
        first: sources.next().ok_or(Error::Usage)?,
        rest: sources.collect(),
    };
    let destination = if output.to_string_lossy() == STREAM {
        Destination::Stdout
    } else {
        Destination::File(PathBuf::from(output))
    };
    Ok(EndpointSelection {
        sources,
        destination,
        notices,
        input_paths,
    })
}

#[must_use]
fn is_network_input(value: &str) -> bool {
    if cfg!(windows) && has_windows_drive_prefix(value) {
        return false;
    }
    let Some((scheme, _)) = value.split_once("://") else {
        return false;
    };
    let mut chars = scheme.chars();
    !scheme.eq_ignore_ascii_case("file")
        && chars.next().is_some_and(|ch| ch.is_ascii_alphabetic())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
}

#[must_use]
fn has_windows_drive_prefix(value: &str) -> bool {
    value.as_bytes().get(1) == Some(&b':')
        && value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
}

#[must_use]
fn file_prefix_suffix<T: Copy + From<u8> + PartialEq>(units: &[T]) -> Option<&[T]> {
    const PREFIX: &[u8] = b"file://";
    let (prefix, suffix) = units.get(..PREFIX.len()).zip(units.get(PREFIX.len()..))?;
    prefix
        .iter()
        .zip(PREFIX)
        .all(|(unit, byte)| *unit == T::from(*byte) || *unit == T::from(byte.to_ascii_uppercase()))
        .then_some(suffix)
}

#[cfg(unix)]
fn strip_file_scheme(input: &OsString) -> OsString {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    match file_prefix_suffix(input.as_os_str().as_bytes()) {
        Some(rest) => OsString::from_vec(rest.to_vec()),
        None => input.clone(),
    }
}

#[cfg(windows)]
fn strip_file_scheme(input: &OsString) -> OsString {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let units: Vec<u16> = input.encode_wide().collect();
    match file_prefix_suffix(&units) {
        Some(rest) => OsString::from_wide(rest),
        None => input.clone(),
    }
}

#[cfg(not(any(unix, windows)))]
fn strip_file_scheme(input: &OsString) -> OsString {
    match input
        .to_str()
        .and_then(|text| file_prefix_suffix(text.as_bytes()))
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
    {
        Some(rest) => OsString::from(rest),
        None => input.clone(),
    }
}
