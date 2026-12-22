use pdf_writer::{Pdf, Ref, TextStr};

use crate::bookmarks::{BookmarkItem, item_count, truncate};
use crate::contracts::{Allowance, Error, PdfBookmarks, PdfDestination};

pub(crate) const MAX_BOOKMARK_ITEMS: usize = 10_000;

#[must_use]
pub(crate) fn clamp_bookmarks(
    tree: Vec<BookmarkItem<PdfDestination>>,
    allowance: &mut Allowance<PdfBookmarks>,
) -> (Vec<BookmarkItem<PdfDestination>>, usize) {
    let (kept, omitted) = truncate(tree, allowance.remaining());
    allowance.debit(item_count(&kept));
    (kept, omitted)
}

pub(crate) struct OutlineNode {
    id: Ref,
    title: String,
    page: Ref,
    left: f32,
    top: f32,
    children: Vec<OutlineNode>,
}

pub(crate) fn allocate_outline(
    items: Vec<BookmarkItem<PdfDestination>>,
    pages: &[Ref],
    alloc: &mut Ref,
) -> Result<Vec<OutlineNode>, Error> {
    let mut nodes = Vec::with_capacity(items.len());
    for item in items {
        let page = pages
            .get(item.destination.page)
            .copied()
            .ok_or(Error::InvariantBroken {
                context: "an outline item names a page outside its document",
            })?;
        let id = alloc.bump();
        let children = allocate_outline(item.children, pages, alloc)?;
        nodes.push(OutlineNode {
            id,
            title: item.title.as_str().to_owned(),
            page,
            left: item.destination.left.get(),
            top: item.destination.top.get(),
            children,
        });
    }
    Ok(nodes)
}

pub(crate) fn write_outline(pdf: &mut Pdf, root: Ref, roots: &[OutlineNode]) -> Result<(), Error> {
    let (Some(first), Some(last)) = (roots.first(), roots.last()) else {
        return Err(Error::InvariantBroken {
            context: "an outline root is written only when it has items",
        });
    };
    let total = count_of(roots)?;
    pdf.outline(root).first(first.id).last(last.id).count(total);
    write_siblings(pdf, roots, root)
}

fn count_of(nodes: &[OutlineNode]) -> Result<i32, Error> {
    i32::try_from(item_total(nodes)).map_err(|_| Error::InvariantBroken {
        context: "outline items exceed the count a PDF can hold",
    })
}

fn item_total(nodes: &[OutlineNode]) -> usize {
    nodes
        .iter()
        .map(|node| 1_usize.saturating_add(item_total(&node.children)))
        .fold(0, usize::saturating_add)
}

fn write_siblings(pdf: &mut Pdf, nodes: &[OutlineNode], parent: Ref) -> Result<(), Error> {
    for (index, node) in nodes.iter().enumerate() {
        let previous = index
            .checked_sub(1)
            .and_then(|position| nodes.get(position))
            .map(|sibling| sibling.id);
        let next = index
            .checked_add(1)
            .and_then(|position| nodes.get(position))
            .map(|sibling| sibling.id);
        {
            let mut item = pdf.outline_item(node.id);
            item.title(TextStr(&node.title)).parent(parent);
            if let Some(id) = previous {
                item.prev(id);
            }
            if let Some(id) = next {
                item.next(id);
            }
            if let (Some(first), Some(last)) = (node.children.first(), node.children.last()) {
                item.first(first.id)
                    .last(last.id)
                    .count(count_of(&node.children)?);
            }
            item.dest().page(node.page).xyz(node.left, node.top, None);
        }
        write_siblings(pdf, &node.children, node.id)?;
    }
    Ok(())
}
