use std::collections::{BTreeMap, BTreeSet};

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};

use super::fonts::{self, EmbeddedFont, EmbeddedNames};
use crate::contracts::FallbackStyle;
use crate::reader_text::{self, Lane, Segment};

const CODES_PER_FONT: usize = 65_535;

#[derive(Debug, Clone, Copy)]
struct Ids {
    type0: Ref,
    cid_font: Ref,
    descriptor: Ref,
    cmap: Ref,
}

impl Ids {
    fn allocate(alloc: &mut Ref) -> Self {
        Self {
            type0: alloc.bump(),
            cid_font: alloc.bump(),
            descriptor: alloc.bump(),
            cmap: alloc.bump(),
        }
    }
}

struct Collection {
    resource: &'static [u8],
    base: &'static [u8],
    encoding: &'static [u8],
    ordering: &'static [u8],
    supplement: i32,
}

#[must_use]
fn collection(lane: Lane) -> Option<Collection> {
    let (resource, base, encoding, ordering, supplement): (
        &'static [u8],
        &'static [u8],
        &'static [u8],
        &'static [u8],
        i32,
    ) = match lane {
        Lane::Chinese => (b"RZh", b"STSong-Light", b"UniGB-UTF16-H", b"GB1", 2),
        Lane::Japanese => (b"RJa", b"HeiseiMin-W3", b"UniJIS-UTF16-H", b"Japan1", 2),
        Lane::Korean => (
            b"RKo",
            b"HYSMyeongJo-Medium",
            b"UniKS-UTF16-H",
            b"Korea1",
            1,
        ),
        Lane::Base | Lane::Other => return None,
    };
    Some(Collection {
        resource,
        base,
        encoding,
        ordering,
        supplement,
    })
}

struct Bundled {
    font: EmbeddedFont<()>,
    codes: BTreeMap<char, u16>,
}

#[derive(Default)]
pub(super) struct ReaderFonts {
    collections: BTreeMap<Lane, (BTreeSet<char>, Option<Ids>)>,

    others: Vec<(FallbackStyle, char)>,
    positions: BTreeMap<(FallbackStyle, char), usize>,
    other_ids: Vec<Ids>,
    bundled: BTreeMap<FallbackStyle, Bundled>,
}

impl ReaderFonts {
    pub(super) fn record(&mut self, text: &str, style: FallbackStyle) {
        for segment in reader_text::segments(text) {
            match segment.lane {
                Lane::Base => {}
                Lane::Chinese | Lane::Japanese | Lane::Korean => {
                    self.collections
                        .entry(segment.lane)
                        .or_default()
                        .0
                        .extend(segment.text.chars());
                }
                Lane::Other => {
                    for character in segment.text.chars() {
                        let next = self.others.len();
                        if *self.positions.entry((style, character)).or_insert(next) == next {
                            self.others.push((style, character));
                        }
                    }
                }
            }
        }
    }

    pub(super) fn allocate(
        &mut self,
        alloc: &mut Ref,
        names: &mut EmbeddedNames,
        subsets: &mut crate::contracts::Allowance<crate::contracts::SubsetBytes>,
    ) {
        for style in [
            FallbackStyle::Regular,
            FallbackStyle::Bold,
            FallbackStyle::Italic,
            FallbackStyle::BoldItalic,
        ] {
            let characters: Vec<_> = self
                .others
                .iter()
                .filter_map(|&(requested, c)| (requested == style).then_some(c))
                .collect();
            if let Some(data) = fonts::bundled(style, &characters, names, subsets.remaining()) {
                self.bundled.insert(
                    style,
                    Bundled {
                        codes: data.codes(),
                        font: data.install(alloc, names, subsets),
                    },
                );
            }
        }
        self.others.retain(|(style, c)| {
            !self
                .bundled
                .get(style)
                .is_some_and(|face| face.codes.contains_key(c))
        });
        self.positions.clear();
        self.positions.extend(
            self.others
                .iter()
                .copied()
                .enumerate()
                .map(|(i, key)| (key, i)),
        );
        for (_, ids) in self.collections.values_mut() {
            *ids = Some(Ids::allocate(alloc));
        }
        self.other_ids = self
            .others
            .chunks(CODES_PER_FONT)
            .map(|_| Ids::allocate(alloc))
            .collect();
    }

    pub(super) fn resources(&self) -> Vec<(Vec<u8>, Ref)> {
        let named = self.collections.iter().filter_map(|(lane, (_, ids))| {
            Some((collection(*lane)?.resource.to_vec(), (*ids)?.type0))
        });
        let others = self
            .other_ids
            .iter()
            .enumerate()
            .map(|(index, ids)| (other_resource(index), ids.type0));
        let bundled = self
            .bundled
            .values()
            .map(|face| (face.font.resource().to_vec(), face.font.type0()));
        named.chain(others).chain(bundled).collect()
    }

    pub(super) fn write(&self, pdf: &mut Pdf) {
        for face in self.bundled.values() {
            fonts::write_embedded_fonts(pdf, std::slice::from_ref(&face.font));
        }
        for (lane, (characters, ids)) in &self.collections {
            if let (Some(font), Some(ids)) = (collection(*lane), *ids) {
                let info = SystemInfo {
                    registry: Str(b"Adobe"),
                    ordering: Str(font.ordering),
                    supplement: font.supplement,
                };
                write_font(
                    pdf,
                    ids,
                    font.base,
                    font.encoding,
                    CidFontType::Type0,
                    info,
                    &[],
                );

                let pairs = characters
                    .iter()
                    .filter_map(|c| Some((u16::try_from(u32::from(*c)).ok()?, *c)));
                write_to_unicode(pdf, ids.cmap, pairs);
            }
        }
        for (characters, ids) in self.others.chunks(CODES_PER_FONT).zip(&self.other_ids) {
            let info = SystemInfo {
                registry: Str(b"Adobe"),
                ordering: Str(b"Identity"),
                supplement: 0,
            };
            let widths: Vec<f32> = characters
                .iter()
                .map(|&(style, c)| reader_text::other_width(style, c))
                .collect();
            write_font(
                pdf,
                *ids,
                b"Arial",
                b"Identity-H",
                CidFontType::Type2,
                info,
                &widths,
            );
            write_to_unicode(
                pdf,
                ids.cmap,
                (1..=u16::MAX).zip(characters.iter().map(|&(_, c)| c)),
            );
        }
    }

    pub(super) fn show(
        &self,
        content: &mut Content,
        segments: &[Segment<'_>],
        base: crate::metrics::Face,
        size: f32,
    ) {
        for segment in segments {
            match segment.lane {
                Lane::Base => {
                    content.set_font(Name(base.resource_name()), size);
                    content.show(Str(&crate::encoding::to_winansi(segment.text)));
                }
                Lane::Chinese | Lane::Japanese | Lane::Korean => {
                    if let Some(font) = collection(segment.lane) {
                        let codes: Vec<u8> = segment
                            .text
                            .encode_utf16()
                            .flat_map(u16::to_be_bytes)
                            .collect();
                        content.set_font(Name(font.resource), size);
                        content.show(Str(&codes));
                    }
                }
                Lane::Other => self.show_others(content, segment.text, size, base.into()),
            }
        }
    }

    pub(super) fn embedded_code(&self, style: FallbackStyle, character: char) -> Option<u16> {
        self.bundled.get(&style)?.codes.get(&character).copied()
    }

    #[allow(
        clippy::expect_used,
        reason = "both the recorded character and bounded CID are proven at use"
    )]
    fn show_others(&self, content: &mut Content, text: &str, size: f32, style: FallbackStyle) {
        #[derive(PartialEq, Eq)]
        enum Resource<'a> {
            Bundled(&'a [u8]),
            Reader(usize),
        }
        let mut font = None;
        let mut codes = Vec::new();
        for character in text.chars() {
            let (resource, code) = if let Some(face) = self.bundled.get(&style)
                && let Some(code) = face.codes.get(&character)
            {
                (Resource::Bundled(face.font.resource()), *code)
            } else {
                let position = self
                    .positions
                    .get(&(style, character))
                    .expect("recorded reader character");

                let code = u16::try_from(position % CODES_PER_FONT + 1).expect("two-byte CID");
                (Resource::Reader(position / CODES_PER_FONT), code)
            };
            if font.as_ref() != Some(&resource) {
                if !codes.is_empty() {
                    content.show(Str(&codes));
                    codes.clear();
                }
                match resource {
                    Resource::Bundled(name) => content.set_font(Name(name), size),
                    Resource::Reader(index) => content.set_font(Name(&other_resource(index)), size),
                };
                font = Some(resource);
            }
            codes.extend(code.to_be_bytes());
        }
        if !codes.is_empty() {
            content.show(Str(&codes));
        }
    }
}

fn other_resource(index: usize) -> Vec<u8> {
    format!("RU{index}").into_bytes()
}

fn write_to_unicode(pdf: &mut Pdf, id: Ref, pairs: impl Iterator<Item = (u16, char)>) {
    let info = SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(b"UCS"),
        supplement: 0,
    };
    let name = Name(b"SoleReaderUnicode");
    let mut cmap = UnicodeCmap::new(name, info);
    for (code, character) in pairs {
        cmap.pair(code, character);
    }
    pdf.cmap(id, &cmap.finish()).name(name).system_info(info);
}

fn write_font(
    pdf: &mut Pdf,
    ids: Ids,
    base: &[u8],
    encoding: &[u8],
    subtype: CidFontType,
    info: SystemInfo<'_>,
    widths: &[f32],
) {
    pdf.type0_font(ids.type0)
        .base_font(Name(base))
        .encoding_predefined(Name(encoding))
        .descendant_font(ids.cid_font)
        .to_unicode(ids.cmap);
    let mut cid_font = pdf.cid_font(ids.cid_font);
    cid_font
        .subtype(subtype)
        .base_font(Name(base))
        .system_info(info)
        .font_descriptor(ids.descriptor)
        .default_width(f32::from(reader_text::FULL_WIDTH));
    if !widths.is_empty() {
        cid_font.widths().consecutive(1, widths.iter().copied());
    }
    cid_font.finish();
    pdf.font_descriptor(ids.descriptor)
        .name(Name(base))
        .flags(FontFlags::NON_SYMBOLIC)
        .bbox(Rect::new(0.0, -200.0, 1_000.0, 900.0))
        .italic_angle(0.0)
        .ascent(880.0)
        .descent(-120.0)
        .cap_height(700.0)
        .stem_v(80.0)
        .finish();
}
