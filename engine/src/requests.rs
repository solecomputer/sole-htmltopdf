use crate::contracts::{
    AcquiredBody, Error, HostError, InputRef, LinkedStylesheets, RenderHost, Requester, Warning,
};

pub(crate) fn assemble(
    inputs: &[InputRef],
    host: &impl RenderHost,
    max_input_bytes: usize,
    warnings: &mut Vec<Warning>,
) -> Result<AcquiredBody, Error> {
    let mut bytes: Vec<u8> = Vec::new();
    let mut origins: Vec<String> = Vec::new();
    let mut failures: Vec<HostError> = Vec::new();

    for input in inputs {
        match input {
            InputRef::Inline {
                bytes: inline,
                origin,
            } => {
                admit(&mut bytes, inline, max_input_bytes)?;
                origins.push(origin.clone());
            }
            InputRef::Path(path) => {
                match host.read_file(path, remaining(&bytes, max_input_bytes), Requester::Caller) {
                    Ok(contents) => {
                        admit(&mut bytes, &contents, max_input_bytes)?;
                        origins.push(path.display().to_string());
                    }
                    Err(cause) => {
                        warnings.push(Warning::ResourceSkipped {
                            path: path.display().to_string(),
                            cause: cause.to_string(),
                        });

                        failures.push(cause);
                    }
                }
            }
        }
    }

    if origins.is_empty() {
        return Err(match <[HostError; 1]>::try_from(failures) {
            Ok([only]) => Error::Host(only),
            Err(many) if many.is_empty() => Error::NoInput,
            Err(many) => Error::AllInputsFailed {
                causes: many.iter().map(ToString::to_string).collect(),
            },
        });
    }

    Ok(AcquiredBody {
        bytes,
        origin: origins.join(", "),
    })
}

const MAX_LINKED_STYLESHEETS: usize = 20;

const MAX_STYLESHEET_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn confine(base: &std::path::Path, href: &str) -> Option<std::path::PathBuf> {
    use std::path::Component;

    let candidate = std::path::Path::new(href);
    if candidate.is_absolute() {
        return None;
    }

    if href.contains("://") || href.starts_with("file:") || href.starts_with("data:") {
        return None;
    }

    let mut depth = 0_i32;
    for component in candidate.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => {
                depth -= 1;

                if depth < 0 {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(base.join(candidate))
}

pub(crate) fn resolve_linked_texts(
    dom: &crate::contracts::Dom,
    host: &impl RenderHost,
    medium: crate::contracts::MediaEnvironment,
    warnings: &mut Vec<Warning>,
) -> LinkedStylesheets {
    let mut allowance = crate::contracts::LinkedAllowance::default();
    resolve_linked_texts_budgeted(dom, host, medium, warnings, &mut allowance)
}

#[must_use]
pub(crate) fn resolve_linked_texts_budgeted(
    dom: &crate::contracts::Dom,
    host: &impl RenderHost,
    medium: crate::contracts::MediaEnvironment,
    warnings: &mut Vec<Warning>,
    allowance: &mut crate::contracts::LinkedAllowance,
) -> LinkedStylesheets {
    use crate::contracts::SheetRef;

    let linked: Vec<(&String, bool)> = dom
        .sheets
        .iter()
        .filter_map(|sheet| match sheet {
            SheetRef::Linked { href, media } => Some((
                href,
                media.as_deref().is_none_or(|list| {
                    crate::css::media_admits_quietly(list, medium) == crate::css::MediaAdmits::Yes
                }),
            )),
            SheetRef::Inline { .. } => None,
        })
        .collect();

    let applicable: Vec<&String> = linked
        .iter()
        .filter_map(|(href, applies)| applies.then_some(*href))
        .collect();

    let crate::contracts::DocumentBase::Directory(base) = &dom.base else {
        if let Some(first) = applicable.first() {
            warnings.push(Warning::StylesheetUnresolvable {
                href: if applicable.len() == 1 {
                    (*first).clone()
                } else {
                    format!("{first} and {} more", applicable.len() - 1)
                },
            });
        }

        return LinkedStylesheets {
            slots: (0..linked.len()).map(|_| None).collect(),
        };
    };

    let mut sheets = Vec::new();
    let room_at_start = MAX_LINKED_STYLESHEETS.saturating_sub(allowance.attempts);

    for (href, applies) in &linked {
        if !*applies {
            sheets.push(None);
            continue;
        }
        if allowance.attempts >= MAX_LINKED_STYLESHEETS {
            sheets.push(None);
            continue;
        }
        allowance.attempts = allowance.attempts.saturating_add(1);
        let Some(path) = confine(base, href) else {
            warnings.push(Warning::StylesheetSkipped {
                path: (*href).clone(),
                cause: "refers outside the document's directory".to_owned(),
            });
            sheets.push(None);
            continue;
        };
        let remaining = MAX_STYLESHEET_BYTES.saturating_sub(allowance.bytes);
        match host.read_file(&path, remaining, Requester::Document) {
            Ok(bytes) => {
                allowance.bytes = allowance.bytes.saturating_add(bytes.len());
                if let Ok(text) = String::from_utf8(bytes) {
                    sheets.push(Some(crate::contracts::AuthorSheet {
                        origin: (*href).clone(),
                        text,
                        base: path.parent().map(std::path::Path::to_path_buf),
                    }));
                } else {
                    warnings.push(Warning::StylesheetSkipped {
                        path: (*href).clone(),
                        cause: "not valid UTF-8".to_owned(),
                    });
                    sheets.push(None);
                }
            }
            Err(cause) => {
                warnings.push(Warning::StylesheetSkipped {
                    path: (*href).clone(),
                    cause: cause.to_string(),
                });
                sheets.push(None);
            }
        }
    }

    if applicable.len() > room_at_start {
        warnings.push(Warning::StylesheetSkipped {
            path: format!("{} more", applicable.len() - room_at_start),
            cause: format!("the {MAX_LINKED_STYLESHEETS}-stylesheet limit was reached"),
        });
    }
    LinkedStylesheets { slots: sheets }
}

fn remaining(buffer: &[u8], limit: usize) -> usize {
    limit.saturating_sub(buffer.len())
}

fn admit(buffer: &mut Vec<u8>, addition: &[u8], limit: usize) -> Result<(), Error> {
    let total = buffer.len().saturating_add(addition.len());
    if total > limit {
        return Err(Error::InputTooLarge { limit });
    }
    buffer.extend_from_slice(addition);
    Ok(())
}
