use super::contracts::{Assets, Skipped, World, populate_images, resolver};

pub(crate) fn resolve_tree(
    node: &mut crate::contracts::BoxNode,
    world: &World<'_>,
    assets: &mut Assets,
    skipped: &mut Vec<Skipped>,
) {
    let mut acquisition = resolver(assets);
    populate_images(node, world, &mut acquisition, skipped);
}
