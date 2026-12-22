use std::collections::HashMap;

use crate::contracts::{BookmarkChoice, BookmarkDepth, Page};
use crate::fragments::{AnchorId, PagePosition};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum HeadingLevel {
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
}

impl HeadingLevel {
    #[must_use]
    pub(crate) fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "h1" => Some(Self::One),
            "h2" => Some(Self::Two),
            "h3" => Some(Self::Three),
            "h4" => Some(Self::Four),
            "h5" => Some(Self::Five),
            "h6" => Some(Self::Six),
            _ => None,
        }
    }
}

#[must_use]
pub(crate) const fn deepest(depth: BookmarkDepth) -> HeadingLevel {
    match depth {
        BookmarkDepth::One => HeadingLevel::One,
        BookmarkDepth::Two => HeadingLevel::Two,
        BookmarkDepth::Three => HeadingLevel::Three,
        BookmarkDepth::Four => HeadingLevel::Four,
        BookmarkDepth::Five => HeadingLevel::Five,
        BookmarkDepth::Six => HeadingLevel::Six,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BookmarkTitle(String);

impl BookmarkTitle {
    #[must_use]
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!collapsed.is_empty()).then_some(Self(collapsed))
    }

    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeadingReading {
    pub(crate) level: HeadingLevel,
    pub(crate) title: Option<BookmarkTitle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeadingRecord {
    pub(crate) anchor: AnchorId,
    pub(crate) reading: HeadingReading,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HeadingEntry<D> {
    pub(crate) level: HeadingLevel,
    pub(crate) title: BookmarkTitle,
    pub(crate) destination: D,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BookmarkItem<D> {
    pub(crate) title: BookmarkTitle,
    pub(crate) destination: D,
    pub(crate) children: Vec<BookmarkItem<D>>,
}

#[must_use]
pub(crate) fn item_count<D>(items: &[BookmarkItem<D>]) -> usize {
    items
        .iter()
        .map(|item| 1_usize.saturating_add(item_count(&item.children)))
        .fold(0, usize::saturating_add)
}

#[must_use]
pub(crate) fn build_tree<D>(
    entries: Vec<HeadingEntry<D>>,
    depth: BookmarkDepth,
) -> Vec<BookmarkItem<D>> {
    let deepest = deepest(depth);
    let mut roots = Vec::new();
    let mut open: Vec<(HeadingLevel, BookmarkItem<D>)> = Vec::new();
    for entry in entries {
        if entry.level > deepest {
            continue;
        }
        while open
            .last()
            .is_some_and(|(open_level, _)| *open_level >= entry.level)
        {
            close_innermost(&mut open, &mut roots);
        }
        open.push((
            entry.level,
            BookmarkItem {
                title: entry.title,
                destination: entry.destination,
                children: Vec::new(),
            },
        ));
    }
    while !open.is_empty() {
        close_innermost(&mut open, &mut roots);
    }
    roots
}

fn close_innermost<D>(
    open: &mut Vec<(HeadingLevel, BookmarkItem<D>)>,
    roots: &mut Vec<BookmarkItem<D>>,
) {
    if let Some((_, item)) = open.pop() {
        match open.last_mut() {
            Some((_, parent)) => parent.children.push(item),
            None => roots.push(item),
        }
    }
}

#[must_use]
pub(crate) fn truncate<D>(
    items: Vec<BookmarkItem<D>>,
    limit: usize,
) -> (Vec<BookmarkItem<D>>, usize) {
    let total = item_count(&items);
    let mut remaining = limit;
    let kept = take_within(items, &mut remaining);
    let kept_count = item_count(&kept);
    (kept, total.saturating_sub(kept_count))
}

fn take_within<D>(items: Vec<BookmarkItem<D>>, remaining: &mut usize) -> Vec<BookmarkItem<D>> {
    let mut kept = Vec::new();
    for item in items {
        if *remaining == 0 {
            break;
        }
        *remaining = remaining.saturating_sub(1);
        let BookmarkItem {
            title,
            destination,
            children,
        } = item;
        let children = take_within(children, remaining);
        kept.push(BookmarkItem {
            title,
            destination,
            children,
        });
    }
    kept
}

#[must_use]
pub(crate) fn heading_entries(
    headings: &[HeadingRecord],
    pages: &[Page],
) -> Vec<HeadingEntry<PagePosition>> {
    let mut placed: HashMap<AnchorId, PagePosition> = HashMap::new();
    for (index, page) in pages.iter().enumerate() {
        for anchor in &page.anchors {
            placed
                .entry(anchor.anchor)
                .or_insert(PagePosition::new(index, anchor.x, anchor.y));
        }
    }
    headings
        .iter()
        .filter_map(|record| {
            let title = record.reading.title.clone()?;
            let destination = placed.get(&record.anchor).copied()?;
            Some(HeadingEntry {
                level: record.reading.level,
                title,
                destination,
            })
        })
        .collect()
}

#[must_use]
pub(crate) fn outline(
    headings: &[HeadingRecord],
    pages: &[Page],
    choice: BookmarkChoice,
    depth: BookmarkDepth,
) -> Vec<BookmarkItem<PagePosition>> {
    match choice {
        BookmarkChoice::Disabled => Vec::new(),
        BookmarkChoice::Enabled => build_tree(heading_entries(headings, pages), depth),
    }
}
