use crate::contracts::{DisplayList, Error, ExternalLinks};
use pdf_writer::types::{ActionType, AnnotationType};
use pdf_writer::{Finish, Pdf, Rect, Ref, Str};

pub(crate) const MAX_LINK_ANNOTATIONS: usize = 10_000;

pub(crate) fn write_link_annotation(
    pdf: &mut Pdf,
    id: Ref,
    link: &crate::contracts::PdfLink,
    page_refs: &[Ref],
) -> Result<(), Error> {
    let destination_page = match &link.target {
        crate::contracts::PdfLinkTarget::External(_) => None,
        crate::contracts::PdfLinkTarget::Destination(destination) => Some(
            page_refs
                .get(destination.page)
                .copied()
                .ok_or(Error::InvariantBroken {
                    context: "a destination names a page outside its document",
                })?,
        ),
    };
    let mut annotation = pdf.annotation(id);
    annotation.subtype(AnnotationType::Link).rect(Rect::new(
        link.x.get(),
        link.y.get(),
        link.x.get() + link.width.get(),
        link.y.get() + link.height.get(),
    ));
    annotation.border(0.0, 0.0, 0.0, None);
    match (&link.target, destination_page) {
        (crate::contracts::PdfLinkTarget::External(uri), None) => {
            annotation
                .action()
                .action_type(ActionType::Uri)
                .uri(Str(uri.as_bytes()));
        }
        (crate::contracts::PdfLinkTarget::Destination(destination), Some(page)) => {
            annotation
                .action()
                .action_type(ActionType::GoTo)
                .destination()
                .page(page)
                .xyz(destination.left.get(), destination.top.get(), None);
        }

        (crate::contracts::PdfLinkTarget::External(_), Some(_))
        | (crate::contracts::PdfLinkTarget::Destination(_), None) => {
            return Err(Error::InvariantBroken {
                context: "a link target and its page lookup disagree",
            });
        }
    }
    annotation.finish();
    Ok(())
}

pub(crate) fn restrict_uri_annotations(list: &mut DisplayList, choice: ExternalLinks) {
    match choice {
        ExternalLinks::Enabled => {}
        ExternalLinks::Disabled => {
            for page in &mut list.pages {
                page.links.retain(|link| {
                    !matches!(link.target, crate::contracts::PdfLinkTarget::External(_))
                });
            }
        }
    }
}

pub(crate) fn clamp_links(
    list: &mut DisplayList,
    allowance: &mut crate::contracts::Allowance<crate::contracts::PdfLinks>,
) -> usize {
    let mut remaining = allowance.remaining();
    let mut omitted = 0_usize;
    for page in &mut list.pages {
        let retained = page.links.len().min(remaining);
        omitted = omitted.saturating_add(page.links.len().saturating_sub(retained));
        page.links.truncate(retained);
        remaining = remaining.saturating_sub(retained);
        allowance.debit(retained);
    }
    omitted
}
