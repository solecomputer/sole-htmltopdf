use std::rc::Rc;

use crate::bookmarks::{BookmarkTitle, HeadingLevel, HeadingReading};
use crate::contracts::{HrefReading, read_href};
use crate::dom::{NON_RENDERED, Node, NodeKind};
use crate::fragments::{ElementEntry, ElementKey, FragmentTable};

const BREAKING_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "br",
    "dd",
    "div",
    "dl",
    "dt",
    "figcaption",
    "figure",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "td",
    "th",
    "tr",
    "ul",
];

pub(super) fn fragment_table(root: &Rc<Node>) -> FragmentTable {
    let mut elements = Vec::new();
    let mut texts = Vec::new();
    let mut base_present = false;
    let mut pending = vec![Rc::clone(root)];
    while let Some(node) = pending.pop() {
        if let Some(tag) = node.tag() {
            let heading = HeadingLevel::from_tag(tag).map(|level| HeadingReading {
                level,
                title: heading_title(&node),
            });
            elements.push(ElementEntry {
                key: ElementKey::new(Rc::as_ptr(&node).addr()),
                id: node.attr("id"),
                anchor_name: if tag == "a" { node.attr("name") } else { None },
                heading,
            });
            if tag == "a"
                && let Some(href) = node.attr("href")
                && let HrefReading::Fragment(text) = read_href(&href)
            {
                texts.push(text.to_owned());
            }
            if tag == "base" && node.attr("href").is_some() {
                base_present = true;
            }
        }

        for child in node.children.borrow().iter().rev() {
            pending.push(Rc::clone(child));
        }
    }
    FragmentTable::build(&elements, &texts, !base_present)
}

enum Step {
    Node(Rc<Node>),
    Space,
}

fn heading_title(heading: &Rc<Node>) -> Option<BookmarkTitle> {
    let mut text = String::new();
    let mut pending = vec![Step::Node(Rc::clone(heading))];
    while let Some(step) = pending.pop() {
        let node = match step {
            Step::Space => {
                text.push(' ');
                continue;
            }
            Step::Node(node) => node,
        };
        match &node.kind {
            NodeKind::Text(content) => text.push_str(content.borrow().as_str()),
            NodeKind::Element { .. } => {
                let tag = node.tag().unwrap_or("");
                if NON_RENDERED.contains(&tag) {
                    continue;
                }
                let breaking = BREAKING_TAGS.contains(&tag);

                if breaking {
                    pending.push(Step::Space);
                }
                for child in node.children.borrow().iter().rev() {
                    pending.push(Step::Node(Rc::clone(child)));
                }
                if breaking {
                    pending.push(Step::Space);
                }
            }
            NodeKind::Document | NodeKind::Doctype { .. } | NodeKind::Comment => {}
        }
    }
    BookmarkTitle::from_text(&text)
}
