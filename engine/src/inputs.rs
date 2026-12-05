use crate::contracts::{
    AuthorSheet, DocumentBase, Error, InputRef, RenderHost, RenderOptions, Requester,
    StylesheetRef, SuppliedStylesheets, UserSheet,
};

pub(crate) struct Prepared {
    pub(crate) sheets: SuppliedStylesheets,
    pub(crate) caller_bytes: usize,
    pub(crate) base: DocumentBase,
}

struct LoadedCss {
    origin: String,
    text: String,
}

#[must_use = "required input preparation failures must stop rendering"]
pub(crate) fn prepare(
    inputs: &[InputRef],
    options: &RenderOptions,
    host: &impl RenderHost,
    body_bytes: usize,
    author_inputs: Vec<StylesheetRef>,
    user_input: Option<StylesheetRef>,
) -> Result<Prepared, Error> {
    let (author, mut caller_bytes) = load_author_sheets(
        author_inputs,
        host,
        body_bytes,
        options.max_input_bytes,
        options.asset_root.as_deref(),
    )?;
    let user = match user_input {
        Some(input) => {
            let loaded = load_css(input, host, caller_bytes, options.max_input_bytes)?;
            caller_bytes = caller_bytes.saturating_add(loaded.text.len());
            Some(UserSheet {
                origin: loaded.origin,
                text: loaded.text,
            })
        }
        None => None,
    };
    let base = inputs
        .iter()
        .find_map(|input| match input {
            InputRef::Path(path) => path
                .parent()
                .map(|dir| DocumentBase::Directory(dir.to_path_buf())),
            InputRef::Inline { .. } => None,
        })
        .unwrap_or_else(|| {
            options
                .asset_root
                .as_deref()
                .map_or(DocumentBase::None, |path| {
                    DocumentBase::Directory(path.to_path_buf())
                })
        });
    Ok(Prepared {
        sheets: SuppliedStylesheets { author, user },
        caller_bytes,
        base,
    })
}

#[must_use = "required author input failures must stop rendering"]
fn load_author_sheets(
    inputs: Vec<StylesheetRef>,
    host: &impl RenderHost,
    already_spent: usize,
    limit: usize,
    inline_base: Option<&std::path::Path>,
) -> Result<(Vec<AuthorSheet>, usize), Error> {
    let mut spent = already_spent;
    let mut sheets = Vec::with_capacity(inputs.len());
    for input in inputs {
        let base = match &input {
            StylesheetRef::Inline { .. } => inline_base.map(std::path::Path::to_path_buf),
            StylesheetRef::Path(path) => path.parent().map(std::path::Path::to_path_buf),
        };
        let loaded = load_css(input, host, spent, limit)?;
        spent = spent.saturating_add(loaded.text.len());
        sheets.push(AuthorSheet {
            origin: loaded.origin,
            text: loaded.text,
            base,
        });
    }
    Ok((sheets, spent))
}

#[must_use = "required stylesheet failures must stop rendering"]
fn load_css(
    input: StylesheetRef,
    host: &impl RenderHost,
    spent: usize,
    limit: usize,
) -> Result<LoadedCss, Error> {
    let (bytes, origin) = match input {
        StylesheetRef::Inline { bytes, origin } => (bytes, origin),
        StylesheetRef::Path(path) => (
            host.read_file(&path, limit.saturating_sub(spent), Requester::Caller)?,
            path.display().to_string(),
        ),
    };
    if bytes.len() > limit.saturating_sub(spent) {
        return Err(Error::RequiredInputTooLarge { origin, limit });
    }
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => {
            return Err(Error::NotUtf8 {
                origin,
                position: error.utf8_error().valid_up_to(),
            });
        }
    };
    Ok(LoadedCss { origin, text })
}
