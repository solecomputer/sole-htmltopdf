use super::contracts::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    Inline { media: Media, bytes: Vec<u8> },

    Relative(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Media {
    Png,
    Jpeg,
    Gif,
    Webp,
}

pub(crate) const MAX_INLINE_ENCODED_BYTES: usize = 6 * 1024 * 1024;

#[must_use]
pub(crate) fn source_fits(src: &str, room: usize) -> bool {
    let source = src.trim();
    if source
        .get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"))
        && let Some((_, payload)) = source.split_once(',')
    {
        decoded_capacity(payload) <= room
    } else {
        true
    }
}

#[must_use]
fn decoded_capacity(payload: &str) -> usize {
    let padding = if payload.ends_with("==") {
        2
    } else {
        usize::from(payload.ends_with('='))
    };
    (payload.len() / 4 * 3).saturating_sub(padding)
}

pub(crate) fn parse_source(src: &str) -> Result<Source, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    let trimmed = src.trim();

    if trimmed.is_empty() {
        return Err(refuse("an image with no source"));
    }

    let scheme_lowered = trimmed
        .split_once(':')
        .map(|(scheme, rest)| (scheme.to_ascii_lowercase(), rest));
    if let Some((scheme, rest)) = scheme_lowered.as_ref()
        && scheme == "data"
    {
        return parse_data_uri(rest);
    }

    if trimmed.contains("://")
        || scheme_lowered
            .as_ref()
            .is_some_and(|(scheme, _)| scheme == "file")
    {
        return Err(refuse(
            "an image named by a URL: this version reads local files and inline data only",
        ));
    }
    if trimmed.starts_with('#') {
        return Err(refuse("an image source that is only a fragment"));
    }
    Ok(Source::Relative(trimmed.to_owned()))
}

fn parse_data_uri(rest: &str) -> Result<Source, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    let (meta, payload) = rest
        .split_once(',')
        .ok_or_else(|| refuse("an inline image with no comma between its type and its data"))?;

    let mut parts = meta.split(';');
    let media = match parts.next().unwrap_or_default().trim() {
        "image/png" => Media::Png,
        "image/jpeg" | "image/jpg" => Media::Jpeg,
        "image/gif" => Media::Gif,
        "image/webp" => Media::Webp,
        "" => return Err(refuse("an inline image that declares no media type")),
        _ => {
            return Err(refuse(
                "an inline image whose media type is not PNG, JPEG, GIF or WebP",
            ));
        }
    };

    let mut base64 = false;
    for parameter in parts {
        if parameter.trim().eq_ignore_ascii_case("base64") {
            base64 = true;
        } else {
            return Err(refuse(
                "an inline image carrying a parameter this version does not accept",
            ));
        }
    }
    if !base64 {
        return Err(refuse(
            "an inline image that is not base64: percent-encoded payloads are not decoded",
        ));
    }
    if payload.len() > MAX_INLINE_ENCODED_BYTES {
        return Err(refuse("an inline image larger than the inline ceiling"));
    }
    let bytes = decode_base64(payload)?;

    let signature_is_png = bytes.get(..4) == Some(&[0x89, b'P', b'N', b'G'][..]);
    let signature_is_jpeg = bytes.get(..2) == Some(&[0xFF, 0xD8][..]);
    let agrees = match media {
        Media::Png => signature_is_png,
        Media::Jpeg => signature_is_jpeg,
        Media::Gif => bytes.starts_with(b"GIF8"),
        Media::Webp => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(&b"WEBP"[..]),
    };
    if !agrees {
        return Err(refuse(
            "an inline image whose declared type disagrees with its own contents",
        ));
    }
    Ok(Source::Inline { media, bytes })
}

fn decode_base64(text: &str) -> Result<Vec<u8>, Error> {
    let refuse = |what: &'static str| Error::ImageRefused { what };
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(refuse(
            "an inline image whose base64 is not a whole number of groups",
        ));
    }
    let value = |byte: u8| -> Option<u32> {
        match byte {
            b'A'..=b'Z' => Some(u32::from(byte - b'A')),
            b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(decoded_capacity(text));
    let groups = bytes.len() / 4;
    for (ordinal, group) in bytes.chunks(4).enumerate() {
        let last = ordinal + 1 == groups;
        if !last && group.contains(&b'=') {
            return Err(refuse(
                "an inline image whose base64 pads before its final group",
            ));
        }
        let (a, b) = (
            group.first().copied().unwrap_or(b'='),
            group.get(1).copied().unwrap_or(b'='),
        );
        let (c, d) = (
            group.get(2).copied().unwrap_or(b'='),
            group.get(3).copied().unwrap_or(b'='),
        );
        let (Some(first), Some(second)) = (value(a), value(b)) else {
            return Err(refuse(
                "an inline image whose base64 holds a character outside the alphabet",
            ));
        };
        let mut packed = (first << 18) | (second << 12);
        let mut produced = 1;
        if c != b'=' {
            let Some(third) = value(c) else {
                return Err(refuse(
                    "an inline image whose base64 holds a character outside the alphabet",
                ));
            };
            packed |= third << 6;
            produced = 2;
        }
        if d != b'=' {
            if c == b'=' {
                return Err(refuse(
                    "an inline image whose base64 pads in the middle of a group",
                ));
            }
            let Some(fourth) = value(d) else {
                return Err(refuse(
                    "an inline image whose base64 holds a character outside the alphabet",
                ));
            };
            packed |= fourth;
            produced = 3;
        }

        let spare = match produced {
            1 => packed & 0xFFFF,
            2 => packed & 0xFF,
            _ => 0,
        };
        if spare != 0 {
            return Err(refuse(
                "an inline image whose base64 sets bits its padding says are unused",
            ));
        }
        let narrow = |shifted: u32| -> u8 { u8::try_from(shifted & 0xFF).unwrap_or_default() };
        let octets = [narrow(packed >> 16), narrow(packed >> 8), narrow(packed)];
        out.extend_from_slice(octets.get(..produced).unwrap_or_default());
    }
    Ok(out)
}
