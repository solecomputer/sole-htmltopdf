use crate::contracts::{FontCaps, StyledNode};

const SMALL_CAP_SCALE: f32 = 0.8;

pub(super) fn split(node: StyledNode) -> Vec<StyledNode> {
    let Some(text) = node.text.as_deref() else {
        return vec![node];
    };
    if node.style.caps == FontCaps::Normal {
        return vec![node];
    }
    let text = node.style.text_transform.apply(text);
    let Ok(smaller) = node
        .style
        .font_size
        .with_size(node.style.font_size.get() * SMALL_CAP_SCALE)
    else {
        return vec![node];
    };
    let mut pieces: Vec<StyledNode> = Vec::new();
    let mut run = String::new();
    let mut run_small = false;
    for character in text.chars() {
        let small =
            character.is_lowercase() && character.to_uppercase().ne(std::iter::once(character));
        if small != run_small && !run.is_empty() {
            pieces.push(piece(&node, &run, run_small, smaller));
            run.clear();
        }
        run_small = small;
        if small {
            run.extend(character.to_uppercase());
        } else {
            run.push(character);
        }
    }
    if !run.is_empty() {
        pieces.push(piece(&node, &run, run_small, smaller));
    }
    if let Some(first) = pieces.first_mut() {
        first.anchor = node.anchor;
    }
    pieces
}

fn piece(
    origin: &StyledNode,
    text: &str,
    small: bool,
    smaller: crate::contracts::FontSize,
) -> StyledNode {
    let mut style = origin.style.clone();

    style.text_transform = crate::contracts::TextTransform::None;
    if small {
        style.font_size = smaller;
    }
    StyledNode {
        tag: None,
        text: Some(text.to_owned()),
        style,
        image: None,
        graphic: None,

        link: origin.link.clone(),
        anchor: None,
        span: origin.span,
        contents: false,
        children: Vec::new(),
    }
}
