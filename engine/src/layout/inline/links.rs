use super::contracts::Run;
use crate::contracts::{Error, Length};

#[must_use = "link geometry errors must be propagated"]
pub(crate) fn push_link_region(
    links: &mut Vec<crate::contracts::FlowLink>,
    owner: &Run,
    positioned: Option<&crate::contracts::PositionedRun>,
    x: f32,
    baseline: f32,
    width: f32,
) -> Result<(), Error> {
    if !owner.marks.paints() {
        return Ok(());
    }

    let Some(target) = owner.link.clone() else {
        return Ok(());
    };

    let (above, below) = positioned.map_or_else(
        || owner.face.ink_extent(owner.font_size.get()),
        |run| (run.selection_above, run.selection_below),
    );

    let baseline = baseline - owner.marks.raise;
    let left = positioned.map_or(0.0, |run| run.selection_left);
    let right = positioned.map_or(width, |run| run.selection_right.max(width));
    let Some(next) = crate::contracts::FlowLink::new(
        target,
        Length::try_new(x + left, "placing a link's left edge")?,
        Length::try_new(baseline - above, "placing a link's top edge")?,
        Length::try_new(right - left, "placing a link's width")?,
        Length::try_new(above + below, "placing a link's height")?,
    ) else {
        return Ok(());
    };
    if let Some(previous) = links.last_mut()
        && previous.merge_adjacent(&next)?
    {
        return Ok(());
    }
    links.push(next);
    Ok(())
}
