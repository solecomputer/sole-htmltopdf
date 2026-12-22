use std::collections::HashMap;

use crate::bookmarks::{HeadingReading, HeadingRecord};
use crate::contracts::{Error, FragmentSourceId, InternalLinks, Length, LinkRefusals, Page};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ElementKey(usize);

impl ElementKey {
    pub(crate) const fn new(address: usize) -> Self {
        Self(address)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct AnchorId(usize);

impl AnchorId {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ElementEntry {
    pub(crate) key: ElementKey,
    pub(crate) id: Option<String>,

    pub(crate) anchor_name: Option<String>,

    pub(crate) heading: Option<HeadingReading>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FragmentTarget {
    Element(AnchorId),

    Top,

    Unresolved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FragmentTable {
    fragments_allowed: bool,
    by_text: HashMap<String, FragmentTarget>,
    marks: HashMap<ElementKey, AnchorId>,
    headings: Vec<HeadingRecord>,
}

impl FragmentTable {
    pub(crate) fn build(
        elements: &[ElementEntry],
        texts: &[String],
        fragments_allowed: bool,
    ) -> Self {
        let mut table = Self {
            fragments_allowed,
            by_text: HashMap::new(),
            marks: HashMap::new(),
            headings: Vec::new(),
        };
        for element in elements {
            if let Some(reading) = &element.heading {
                let anchor = table.mark(element.key);
                table.headings.push(HeadingRecord {
                    anchor,

                    reading: reading.clone(),
                });
            }
        }
        if !fragments_allowed {
            return table;
        }
        let mut ids: HashMap<&str, ElementKey> = HashMap::new();
        let mut names: HashMap<&str, ElementKey> = HashMap::new();
        for element in elements {
            if let Some(id) = element.id.as_deref() {
                ids.entry(id).or_insert(element.key);
            }
            if let Some(name) = element.anchor_name.as_deref() {
                names.entry(name).or_insert(element.key);
            }
        }
        for text in texts {
            if table.by_text.contains_key(text) {
                continue;
            }
            let target = match resolve(text, &ids, &names) {
                Lookup::Element(key) => FragmentTarget::Element(table.mark(key)),
                Lookup::Top => FragmentTarget::Top,
                Lookup::Unresolved => FragmentTarget::Unresolved,
            };
            table.by_text.insert(text.clone(), target);
        }
        table
    }

    pub(crate) const fn fragments_allowed(&self) -> bool {
        self.fragments_allowed
    }

    pub(crate) fn headings(&self) -> &[HeadingRecord] {
        &self.headings
    }

    pub(crate) fn target(&self, text: &str) -> FragmentTarget {
        self.by_text
            .get(text)
            .copied()
            .unwrap_or(FragmentTarget::Unresolved)
    }

    pub(crate) fn anchor_of(&self, key: ElementKey) -> Option<AnchorId> {
        self.marks.get(&key).copied()
    }

    fn mark(&mut self, key: ElementKey) -> AnchorId {
        let next = AnchorId(self.marks.len());
        *self.marks.entry(key).or_insert(next)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FragmentSources {
    targets: Vec<FragmentTarget>,

    refused_relative: usize,

    refused_furniture: usize,

    headings: Vec<HeadingRecord>,
}

impl FragmentSources {
    pub(crate) fn record_headings(&mut self, headings: &[HeadingRecord]) {
        self.headings = headings.to_vec();
    }

    pub(crate) fn headings(&self) -> &[HeadingRecord] {
        &self.headings
    }

    pub(crate) fn admit(&mut self, target: FragmentTarget) -> FragmentSourceId {
        let id = FragmentSourceId::new(self.targets.len());
        self.targets.push(target);
        id
    }

    pub(crate) fn refuse_relative(&mut self) {
        self.refused_relative = self.refused_relative.saturating_add(1);
    }

    pub(crate) fn refuse_furniture(&mut self) {
        self.refused_furniture = self.refused_furniture.saturating_add(1);
    }

    pub(crate) fn targets(&self) -> &[FragmentTarget] {
        &self.targets
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PagePosition {
    page: usize,
    x: Length,
    y: Length,
}

impl PagePosition {
    pub(crate) const fn new(page: usize, x: Length, y: Length) -> Self {
        Self { page, x, y }
    }

    pub(crate) const fn page(self) -> usize {
        self.page
    }

    pub(crate) const fn x(self) -> Length {
        self.x
    }

    pub(crate) const fn y(self) -> Length {
        self.y
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FragmentDestination {
    DocumentTop,

    Position(PagePosition),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct FragmentDestinations {
    by_source: Vec<Option<FragmentDestination>>,
}

impl FragmentDestinations {
    pub(crate) fn lookup(
        &self,
        id: FragmentSourceId,
    ) -> Result<Option<FragmentDestination>, Error> {
        self.by_source
            .get(id.index())
            .copied()
            .ok_or(Error::InvariantBroken {
                context: "a fragment link names a source outside its document's registry",
            })
    }
}

pub(crate) fn resolve_document(
    sources: &FragmentSources,
    pages: &[Page],
    internal: InternalLinks,
    refusals: &mut LinkRefusals,
) -> FragmentDestinations {
    if internal == InternalLinks::Disabled {
        return FragmentDestinations {
            by_source: vec![None; sources.targets().len()],
        };
    }

    let mut placed: HashMap<AnchorId, PagePosition> = HashMap::new();
    for (index, page) in pages.iter().enumerate() {
        for anchor in &page.anchors {
            placed.insert(anchor.anchor, PagePosition::new(index, anchor.x, anchor.y));
        }
    }
    let by_source: Vec<Option<FragmentDestination>> = sources
        .targets()
        .iter()
        .map(|target| match target {
            FragmentTarget::Top => Some(FragmentDestination::DocumentTop),
            FragmentTarget::Element(anchor) => placed
                .get(anchor)
                .copied()
                .map(FragmentDestination::Position),
            FragmentTarget::Unresolved => None,
        })
        .collect();
    let unreachable = by_source.iter().filter(|entry| entry.is_none()).count();
    refusals.count_fragments(unreachable);
    count_policy_refusals(sources, internal, refusals);
    FragmentDestinations { by_source }
}

pub(crate) fn count_policy_refusals(
    sources: &FragmentSources,
    internal: InternalLinks,
    refusals: &mut LinkRefusals,
) {
    if internal == InternalLinks::Disabled {
        return;
    }
    refusals.count_fragment_policy(sources.refused_relative, sources.refused_furniture);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lookup {
    Element(ElementKey),
    Top,
    Unresolved,
}

fn resolve(
    text: &str,
    ids: &HashMap<&str, ElementKey>,
    names: &HashMap<&str, ElementKey>,
) -> Lookup {
    if text.is_empty() {
        return Lookup::Top;
    }
    if let Some(key) = find(text, ids, names) {
        return Lookup::Element(key);
    }
    let decoded = decode_utf8(text);
    if decoded != text
        && let Some(key) = find(&decoded, ids, names)
    {
        return Lookup::Element(key);
    }
    if decoded.eq_ignore_ascii_case("top") {
        Lookup::Top
    } else {
        Lookup::Unresolved
    }
}

fn find(
    text: &str,
    ids: &HashMap<&str, ElementKey>,
    names: &HashMap<&str, ElementKey>,
) -> Option<ElementKey> {
    ids.get(text).or_else(|| names.get(text)).copied()
}

fn decode_utf8(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let escape = if byte == b'%' {
            bytes
                .get(index + 1)
                .and_then(|&high| hex_value(high))
                .zip(bytes.get(index + 2).and_then(|&low| hex_value(low)))
        } else {
            None
        };
        if let Some((high, low)) = escape {
            decoded.push(high * 16 + low);
            index += 3;
        } else {
            decoded.push(byte);
            index += 1;
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

const fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}
