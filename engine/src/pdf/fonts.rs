use super::reader::ReaderFonts;
use crate::contracts::{DisplayItem, DisplayList, FallbackStyle};
use crate::metrics::Face;
use pdf_writer::Finish;
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Name, Pdf, Rect, Ref, Str};
use read_fonts::TableProvider;
use std::collections::{BTreeMap, BTreeSet};

const MAX_SUBSET_BYTES_PER_FACE: usize = 8 * 1024 * 1024;

pub(crate) const MAX_SUBSET_BYTES_PER_DOCUMENT: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CidKey {
    glyph: u16,
    extraction: String,
}

#[derive(Debug)]
pub(crate) enum EmbeddedNames {
    Singleton,
    Compound { next: usize },
}

#[derive(Clone, Copy)]
enum FontSlot {
    Authored(usize),
    Bundled(FallbackStyle),
}

#[must_use]
fn fallback_labels(style: FallbackStyle) -> (&'static str, &'static str, &'static str) {
    match style {
        FallbackStyle::Regular => ("Fallback", "SOLEFB", "LiberationSans"),
        FallbackStyle::Bold => ("FallbackBold", "SOLEBD", "LiberationSans-Bold"),
        FallbackStyle::Italic => ("FallbackItalic", "SOLEIT", "LiberationSans-Italic"),
        FallbackStyle::BoldItalic => ("FallbackBoldItalic", "SOLEBI", "LiberationSans-BoldItalic"),
    }
}

struct EmbeddedLabels {
    base_name: Vec<u8>,
    cmap_name: CmapName,
}

#[derive(Debug)]
enum CmapName {
    Singleton(Vec<u8>),
    Shared(Vec<u8>),
}

impl CmapName {
    #[must_use]
    fn program(&self) -> &[u8] {
        match self {
            Self::Singleton(name) | Self::Shared(name) => name,
        }
    }

    #[must_use]
    fn dictionary<'a>(&'a self, resource: &'a [u8]) -> &'a [u8] {
        match self {
            Self::Singleton(_) => resource,
            Self::Shared(name) => name,
        }
    }
}

impl EmbeddedNames {
    #[must_use]
    fn current(&self, slot: FontSlot, is_subset: bool) -> Option<EmbeddedLabels> {
        match (self, slot) {
            (Self::Singleton, FontSlot::Bundled(style)) => {
                let (resource, tag, full) = fallback_labels(style);
                Some(EmbeddedLabels {
                    base_name: if is_subset {
                        format!("{tag}+Sole{resource}").into_bytes()
                    } else {
                        full.as_bytes().to_vec()
                    },
                    cmap_name: CmapName::Shared(format!("Sole{resource}Unicode").into_bytes()),
                })
            }
            (Self::Singleton, FontSlot::Authored(position)) => Some(EmbeddedLabels {
                base_name: format!("E27Subset{position}").into_bytes(),
                cmap_name: CmapName::Singleton(format!("E27Unicode{position}").into_bytes()),
            }),
            (Self::Compound { next }, FontSlot::Authored(_) | FontSlot::Bundled(_)) => {
                let tag = subset_tag(*next)?;
                Some(EmbeddedLabels {
                    base_name: if is_subset {
                        format!("{tag}+SoleFont{next}")
                    } else if let FontSlot::Bundled(style) = slot {
                        fallback_labels(style).2.to_owned()
                    } else {
                        format!("SoleWholeFont{next}")
                    }
                    .into_bytes(),
                    cmap_name: CmapName::Shared(format!("SoleUnicode{next}").into_bytes()),
                })
            }
        }
    }

    fn advance(&mut self) {
        if let Self::Compound { next } = self {
            *next = next.saturating_add(1);
        }
    }
}

const SUBSET_TAG_WIDTH: usize = 6;

const SUBSET_TAG_RADIX: usize = 26;

#[must_use]
fn subset_tag(mut ordinal: usize) -> Option<String> {
    let mut tag = [b'A'; SUBSET_TAG_WIDTH];
    for letter in tag.iter_mut().rev() {
        let digit = u8::try_from(ordinal % SUBSET_TAG_RADIX).ok()?;
        *letter = b'A'.checked_add(digit)?;
        ordinal /= SUBSET_TAG_RADIX;
    }
    if ordinal != 0 {
        return None;
    }
    String::from_utf8(tag.to_vec()).ok()
}

pub(crate) struct EmbeddedData<F = crate::font::FontId> {
    face: F,
    resource: Vec<u8>,
    base_name: Vec<u8>,
    bytes: Vec<u8>,
    cid_to_gid: Vec<u8>,
    widths: Vec<f32>,
    cmap: Vec<u8>,
    cmap_name: CmapName,
    cids: BTreeMap<CidKey, u16>,
    bbox: [f32; 4],
    italic_angle: f32,
    ascent: f32,
    descent: f32,
}

pub(crate) struct EmbeddedFont<F = crate::font::FontId> {
    data: EmbeddedData<F>,
    type0: Ref,
    cid_font: Ref,
    descriptor: Ref,
    font_file: Ref,
    gid_map: Ref,
    cmap: Ref,
}

impl EmbeddedData {}

impl<F: Copy> EmbeddedFont<F> {
    pub(crate) fn resource(&self) -> &[u8] {
        &self.data.resource
    }

    pub(crate) fn face(&self) -> F {
        self.data.face
    }

    pub(crate) const fn type0(&self) -> Ref {
        self.type0
    }

    pub(crate) fn cid(&self, key: &CidKey) -> Option<u16> {
        self.data.cids.get(key).copied()
    }
}

pub(crate) fn emitted_gid(
    is_subset: bool,
    remapper: &subsetter::GlyphRemapper,
    original: u16,
) -> Option<u16> {
    if is_subset {
        remapper.get(original)
    } else {
        Some(original)
    }
}

pub(crate) struct FontObjects {
    base: Vec<(Face, Ref)>,
    embedded: Vec<EmbeddedFont>,
    reader: ReaderFonts,
    unembedded: usize,
}

impl FontObjects {
    pub(crate) fn base(&self) -> &[(Face, Ref)] {
        &self.base
    }

    pub(crate) fn embedded(&self) -> &[EmbeddedFont] {
        &self.embedded
    }

    pub(crate) const fn reader(&self) -> &ReaderFonts {
        &self.reader
    }

    pub(crate) const fn unembedded(&self) -> usize {
        self.unembedded
    }
}

fn allocate_embedded<F>(data: EmbeddedData<F>, alloc: &mut Ref) -> EmbeddedFont<F> {
    EmbeddedFont {
        data,
        type0: alloc.bump(),
        cid_font: alloc.bump(),
        descriptor: alloc.bump(),
        font_file: alloc.bump(),
        gid_map: alloc.bump(),
        cmap: alloc.bump(),
    }
}

pub(crate) fn allocate_fonts(
    list: &DisplayList,
    fonts: &crate::font::FontTable,
    alloc: &mut Ref,
    subsets: &mut crate::contracts::Allowance<crate::contracts::SubsetBytes>,
    names: &mut EmbeddedNames,
) -> FontObjects {
    let base = faces_used(list)
        .into_iter()
        .map(|face| (face, alloc.bump()))
        .collect();
    let (embedded_data, unembedded) =
        prepare_embedded_fonts_bounded(list, fonts, subsets, MAX_SUBSET_BYTES_PER_FACE, names);
    let embedded = embedded_data
        .into_iter()
        .map(|data| allocate_embedded(data, alloc))
        .collect::<Vec<EmbeddedFont>>();
    let mut reader = ReaderFonts::default();
    for item in list.pages.iter().flat_map(|page| &page.items) {
        if let DisplayItem::Text {
            text,
            positioned,
            face,
            ..
        } = item
            && !positioned
                .as_ref()
                .is_some_and(|run| embedded.iter().any(|font| font.data.face == run.face))
        {
            reader.record(text, (*face).into());
        }
    }
    reader.allocate(alloc, names, subsets);
    FontObjects {
        base,
        embedded,
        reader,
        unembedded,
    }
}

pub(crate) fn run_keys(run: &crate::font::PositionedRun) -> Vec<CidKey> {
    let mut seen = BTreeSet::new();
    run.glyphs
        .iter()
        .map(|glyph| {
            let extraction = if seen.insert(glyph.cluster) {
                let start = usize::try_from(glyph.cluster).unwrap_or(run.source.len());

                let end = run
                    .glyphs
                    .iter()
                    .filter_map(|next| usize::try_from(next.cluster).ok())
                    .filter(|next| *next > start)
                    .min()
                    .unwrap_or(run.source.len());
                run.source.get(start..end).unwrap_or_default().to_owned()
            } else {
                String::new()
            };
            CidKey {
                glyph: glyph.id,
                extraction,
            }
        })
        .collect()
}

fn authored_uses(list: &DisplayList) -> Vec<(crate::font::FontId, Vec<CidKey>)> {
    let mut uses: Vec<(crate::font::FontId, Vec<CidKey>)> = Vec::new();
    for page in &list.pages {
        for item in &page.items {
            let DisplayItem::Text {
                positioned: Some(run),
                ..
            } = item
            else {
                continue;
            };
            let position = uses
                .iter()
                .position(|(face, _)| *face == run.face)
                .unwrap_or_else(|| {
                    uses.push((run.face, Vec::new()));
                    uses.len().saturating_sub(1)
                });
            if let Some((_, keys)) = uses.get_mut(position) {
                for key in run_keys(run) {
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
            }
        }
    }
    uses
}

#[must_use]
pub(crate) fn prepare_embedded_fonts_bounded(
    list: &DisplayList,
    fonts: &crate::font::FontTable,
    subsets: &mut crate::contracts::Allowance<crate::contracts::SubsetBytes>,
    max_face_bytes: usize,
    names: &mut EmbeddedNames,
) -> (Vec<EmbeddedData>, usize) {
    let mut prepared = Vec::new();
    let mut refused = 0_usize;
    for (position, (face, keys)) in authored_uses(list).into_iter().enumerate() {
        if subsets.remaining() == 0 {
            refused = refused.saturating_add(1);
            continue;
        }
        let Some(entry) = fonts.entry(face) else {
            refused = refused.saturating_add(1);
            continue;
        };
        let data = prepare_face(
            face,
            &entry.bytes,
            (entry.ascent, entry.descent),
            keys,
            FontSlot::Authored(position),
            max_face_bytes.min(subsets.remaining()),
            names,
        );
        if let Some(data) = data {
            subsets.debit(data.bytes.len());
            names.advance();
            prepared.push(data);
        } else {
            refused = refused.saturating_add(1);
        }
    }
    (prepared, refused)
}

pub(super) fn bundled(
    style: FallbackStyle,
    characters: &[char],
    names: &EmbeddedNames,
    remaining: usize,
) -> Option<EmbeddedData<()>> {
    if remaining == 0 {
        return None;
    }
    let keys: Vec<_> = characters
        .iter()
        .filter_map(|&character| {
            let (glyph, _) = crate::reader_text::fallback_glyph(style, character)?;
            Some(CidKey {
                glyph,
                extraction: character.to_string(),
            })
        })
        .collect();
    if keys.is_empty() {
        return None;
    }
    let source = crate::reader_text::fallback_source(style);
    let hhea = harfrust::FontRef::new(source).ok()?.hhea().ok()?;
    prepare_face(
        (),
        source,
        (hhea.ascender().to_i16(), hhea.descender().to_i16()),
        keys,
        FontSlot::Bundled(style),
        remaining.min(MAX_SUBSET_BYTES_PER_FACE),
        names,
    )
}

impl EmbeddedData<()> {
    pub(super) fn install(
        self,
        alloc: &mut Ref,
        names: &mut EmbeddedNames,
        subsets: &mut crate::contracts::Allowance<crate::contracts::SubsetBytes>,
    ) -> EmbeddedFont<()> {
        subsets.debit(self.bytes.len());
        names.advance();
        allocate_embedded(self, alloc)
    }

    pub(super) fn codes(&self) -> BTreeMap<char, u16> {
        self.cids
            .iter()
            .filter_map(|(key, cid)| Some((key.extraction.chars().next()?, *cid)))
            .collect()
    }
}

fn prepare_face<F>(
    face: F,
    source: &[u8],
    (ascent, descent): (i16, i16),
    keys: Vec<CidKey>,
    slot: FontSlot,
    max_face_bytes: usize,
    names: &EmbeddedNames,
) -> Option<EmbeddedData<F>> {
    let font = harfrust::FontRef::new(source).ok()?;
    let head = font.head().ok()?;
    let hmtx = font.hmtx().ok()?;
    if keys.len() >= usize::from(u16::MAX) {
        return None;
    }
    let mut remapper = subsetter::GlyphRemapper::new();
    for key in &keys {
        remapper.remap(key.glyph);
    }
    let subset =
        crate::font::subset(source, &remapper).filter(|subset| subset.len() < source.len());
    let is_subset = subset.is_some();
    let bytes = subset.unwrap_or_else(|| source.to_vec());
    if bytes.len() > max_face_bytes {
        return None;
    }
    let labels = names.current(slot, is_subset)?;

    let mut cids = BTreeMap::new();
    let mut cid_to_gid = vec![0_u8, 0_u8];
    let mut widths = vec![0.0_f32];

    let upem = f32::from(head.units_per_em());
    let info = SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(b"Identity"),
        supplement: 0,
    };
    let mut cmap = UnicodeCmap::new(Name(labels.cmap_name.program()), info);
    for (index, key) in keys.into_iter().enumerate() {
        let Ok(cid) = u16::try_from(index.saturating_add(1)) else {
            return None;
        };
        let emitted_gid = emitted_gid(is_subset, &remapper, key.glyph)?;
        cid_to_gid.extend_from_slice(&emitted_gid.to_be_bytes());
        let advance = hmtx
            .advance(read_fonts::types::GlyphId::new(u32::from(key.glyph)))
            .map_or(0.0, |width| f32::from(width) * 1_000.0 / upem);
        widths.push(advance);
        cmap.pair_with_multiple(cid, key.extraction.chars());
        cids.insert(key, cid);
    }
    let scale = 1_000.0 / upem;
    Some(EmbeddedData {
        face,
        resource: match slot {
            FontSlot::Authored(position) => format!("EF{position}").into_bytes(),
            FontSlot::Bundled(style) => fallback_labels(style).0.as_bytes().to_vec(),
        },
        italic_angle: match slot {
            FontSlot::Authored(_) => 0.0,
            FontSlot::Bundled(_) => font.post().ok()?.italic_angle().to_f32(),
        },
        base_name: labels.base_name,
        bytes,
        cid_to_gid,
        widths,
        cmap: cmap.finish().to_vec(),
        cmap_name: labels.cmap_name,
        cids,
        bbox: [
            f32::from(head.x_min()) * scale,
            f32::from(head.y_min()) * scale,
            f32::from(head.x_max()) * scale,
            f32::from(head.y_max()) * scale,
        ],
        ascent: f32::from(ascent) * scale,
        descent: f32::from(descent) * scale,
    })
}

fn faces_used(list: &DisplayList) -> Vec<Face> {
    let mut faces: Vec<Face> = Vec::new();
    for page in &list.pages {
        for item in &page.items {
            if let DisplayItem::Text { face, .. } = item
                && !faces.contains(face)
            {
                faces.push(*face);
            }
        }
    }
    faces
}

pub(crate) fn write_fonts(pdf: &mut Pdf, font_ids: &[(Face, Ref)]) {
    for (face, font_id) in font_ids {
        pdf.type1_font(*font_id)
            .base_font(Name(face.base_font().as_bytes()))
            .encoding_predefined(Name(b"WinAnsiEncoding"))
            .finish();
    }
}

pub(crate) fn write_embedded_fonts<F>(pdf: &mut Pdf, fonts: &[EmbeddedFont<F>]) {
    let info = SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(b"Identity"),
        supplement: 0,
    };
    for font in fonts {
        let base_name = Name(&font.data.base_name);
        pdf.type0_font(font.type0)
            .base_font(base_name)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(font.cid_font)
            .to_unicode(font.cmap);
        let mut cid_font = pdf.cid_font(font.cid_font);
        cid_font
            .subtype(CidFontType::Type2)
            .base_font(base_name)
            .system_info(info)
            .font_descriptor(font.descriptor)
            .default_width(0.0)
            .cid_to_gid_map_stream(font.gid_map);
        cid_font
            .widths()
            .consecutive(0, font.data.widths.iter().copied());
        cid_font.finish();

        pdf.font_descriptor(font.descriptor)
            .name(base_name)
            .flags(if font.data.italic_angle == 0.0 {
                FontFlags::NON_SYMBOLIC
            } else {
                FontFlags::NON_SYMBOLIC | FontFlags::ITALIC
            })
            .bbox(Rect::new(
                font.data.bbox[0],
                font.data.bbox[1],
                font.data.bbox[2],
                font.data.bbox[3],
            ))
            .italic_angle(font.data.italic_angle)
            .ascent(font.data.ascent)
            .descent(font.data.descent)
            .cap_height(font.data.ascent)
            .stem_v(80.0)
            .font_file2(font.font_file);
        let length = i32::try_from(font.data.bytes.len()).unwrap_or(i32::MAX);
        pdf.stream(font.font_file, &font.data.bytes)
            .pair(Name(b"Length1"), length);
        pdf.stream(font.gid_map, &font.data.cid_to_gid);
        pdf.cmap(font.cmap, &font.data.cmap)
            .name(Name(font.data.cmap_name.dictionary(&font.data.resource)))
            .system_info(info);
    }
}
