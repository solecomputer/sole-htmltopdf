use super::SpecifiedDisplay;
use crate::dom::Node;

pub(super) fn list_of(
    node: &std::rc::Rc<Node>,
    marker: crate::contracts::ListStyleType,
    position: crate::contracts::ListPosition,
    image: crate::contracts::ListImage,
    display: SpecifiedDisplay,
) -> crate::contracts::ListStyle {
    let number = |tag: &str, name: &str| {
        (node.tag() == Some(tag))
            .then(|| node.attr(name))
            .flatten()
            .and_then(|raw| crate::list_markers::html_integer(&raw))
    };
    crate::contracts::ListStyle {
        marker,
        image,
        position,
        item: matches!(display, SpecifiedDisplay::ListItem) && node.tag().is_some(),
        start: number("ol", "start"),
        value: number("li", "value"),
        reversed: node.tag() == Some("ol") && node.attr("reversed").is_some(),
    }
}
