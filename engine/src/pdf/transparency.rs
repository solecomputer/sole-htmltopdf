use crate::contracts::{DisplayItem, DisplayList, Opacity};
use pdf_writer::{Content, Finish, Name, Pdf, Ref};

pub(crate) type NamedState = (Opacity, Ref, Vec<u8>);

fn faded(item: &DisplayItem, assets: &crate::contracts::Assets) -> Vec<Opacity> {
    match item {
        DisplayItem::Shadow { layers, .. } => layers
            .iter()
            .map(|(_, opacity)| *opacity)
            .filter(|opacity| !opacity.is_one())
            .collect(),
        DisplayItem::Image { opacity, asset, .. }
            if !opacity.is_one()
                && assets
                    .get(crate::contracts::AssetId::from_index(*asset))
                    .is_some() =>
        {
            vec![*opacity]
        }
        DisplayItem::Vector { opacity, .. } if !opacity.is_one() => vec![*opacity],
        DisplayItem::Image { .. }
        | DisplayItem::Vector { .. }
        | DisplayItem::Text { .. }
        | DisplayItem::Rect { .. }
        | DisplayItem::RadialFill { .. }
        | DisplayItem::RoundedFill { .. }
        | DisplayItem::RoundedRing { .. }
        | DisplayItem::Ring { .. }
        | DisplayItem::Wave { .. } => Vec::new(),
    }
}

pub(crate) fn states_used(list: &DisplayList, assets: &crate::contracts::Assets) -> Vec<Opacity> {
    let mut used: Vec<Opacity> = Vec::new();
    for page in &list.pages {
        for opacity in page.items.iter().flat_map(|item| faded(item, assets)) {
            if !used.iter().any(|seen| seen.key() == opacity.key()) {
                used.push(opacity);
            }
        }
    }
    used
}

pub(crate) fn states_on_page<'a>(
    states: &'a [NamedState],
    items: &[DisplayItem],
    assets: &crate::contracts::Assets,
) -> Vec<&'a NamedState> {
    states
        .iter()
        .filter(|(opacity, ..)| {
            items
                .iter()
                .flat_map(|item| faded(item, assets))
                .any(|used| used.key() == opacity.key())
        })
        .collect()
}

pub(crate) fn write_states(pdf: &mut Pdf, states: &[NamedState]) {
    for (opacity, id, _) in states {
        write_state(pdf, *id, *opacity);
    }
}

pub(crate) fn write_state(pdf: &mut Pdf, id: Ref, opacity: Opacity) {
    let mut state = pdf.ext_graphics(id);
    state.non_stroking_alpha(opacity.get());
    state.stroking_alpha(opacity.get());
    state.finish();
}

pub(crate) fn open(
    content: &mut Content,
    opacity: Opacity,
    on_this_page: &[&NamedState],
) -> Option<bool> {
    if opacity.is_one() {
        return Some(false);
    }
    let (_, _, name) = on_this_page
        .iter()
        .find(|(state, ..)| state.key() == opacity.key())?;
    content.save_state();
    content.set_parameters(Name(name));
    Some(true)
}
