use html5ever::ns;

use super::contracts::{SvgRefusal, SvgVerdict};
use crate::dom::{Node, NodeKind};

const CONTAINER: &str = "g";

const SHAPES: [&str; 6] = ["rect", "circle", "ellipse", "polygon", "polyline", "path"];

const ROOT_ATTRS: [&str; 4] = ["viewBox", "width", "height", "preserveAspectRatio"];

const TRANSFORM: [&str; 1] = ["transform"];

const PAINT: [&str; 9] = [
    "fill",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
];

const INERT: [&str; 5] = ["version", "id", "class", "focusable", "role"];

const DEFAULT_ASPECT: &str = "xMidYMid meet";

#[must_use = "a refused or drawn verdict must reach its caller"]
pub(crate) fn classify(root: &Node) -> SvgVerdict {
    match check_root(root) {
        Ok(()) => SvgVerdict::Drawable,
        Err(refusal) => SvgVerdict::Refused(refusal),
    }
}

fn check_root(root: &Node) -> Result<(), SvgRefusal> {
    if root.namespace() != Some(&ns!(svg)) || root.tag() != Some("svg") {
        return Err(SvgRefusal::ForeignNamespace);
    }
    let attrs = attributes(root);
    for (name, value) in &attrs {
        if name == "preserveAspectRatio" && value.trim() != DEFAULT_ASPECT {
            return Err(SvgRefusal::UnsupportedValue);
        }
    }
    check_names(&attrs, &[&ROOT_ATTRS, &PAINT])?;
    check_children(root)
}

fn check_children(parent: &Node) -> Result<(), SvgRefusal> {
    for child in parent.children.borrow().iter() {
        match &child.kind {
            NodeKind::Text(text) => {
                if !text.borrow().trim().is_empty() {
                    return Err(SvgRefusal::Text);
                }
            }
            NodeKind::Element { .. } => check_element(child)?,
            NodeKind::Comment | NodeKind::Document | NodeKind::Doctype { .. } => {}
        }
    }
    Ok(())
}

fn check_element(node: &Node) -> Result<(), SvgRefusal> {
    if node.namespace() != Some(&ns!(svg)) {
        return Err(SvgRefusal::ForeignNamespace);
    }
    let attrs = attributes(node);
    match node.tag() {
        Some(CONTAINER) => {
            check_names(&attrs, &[&PAINT, &TRANSFORM])?;
            check_children(node)
        }
        Some(shape) if SHAPES.contains(&shape) => {
            check_names(&attrs, &[&PAINT, &TRANSFORM, shape_geometry(shape)])?;
            check_shape_is_leaf(node)
        }
        _ => Err(SvgRefusal::UnsupportedElement),
    }
}

fn shape_geometry(shape: &str) -> &'static [&'static str] {
    match shape {
        "rect" => &["x", "y", "width", "height"],
        "circle" => &["cx", "cy", "r"],
        "ellipse" => &["cx", "cy", "rx", "ry"],
        "polygon" | "polyline" => &["points"],
        _ => &["d"],
    }
}

fn check_shape_is_leaf(node: &Node) -> Result<(), SvgRefusal> {
    for child in node.children.borrow().iter() {
        match &child.kind {
            NodeKind::Text(text) => {
                if !text.borrow().trim().is_empty() {
                    return Err(SvgRefusal::Text);
                }
            }
            NodeKind::Comment | NodeKind::Document | NodeKind::Doctype { .. } => {}
            NodeKind::Element { .. } => return Err(SvgRefusal::UnsupportedElement),
        }
    }
    Ok(())
}

fn check_names(attrs: &[(String, String)], sets: &[&[&str]]) -> Result<(), SvgRefusal> {
    for (name, _) in attrs {
        let is_inert = name == "xmlns"
            || name.starts_with("xmlns:")
            || name.starts_with("aria-")
            || name.starts_with("data-")
            || INERT.contains(&name.as_str());
        let is_allowed = sets.iter().any(|set| set.contains(&name.as_str()));
        if !is_inert && !is_allowed {
            return Err(SvgRefusal::UnsupportedAttribute);
        }
    }
    Ok(())
}

fn attributes(node: &Node) -> Vec<(String, String)> {
    match &node.kind {
        NodeKind::Element { attrs, .. } => attrs.borrow().clone(),
        NodeKind::Document | NodeKind::Doctype { .. } | NodeKind::Text(_) | NodeKind::Comment => {
            Vec::new()
        }
    }
}
