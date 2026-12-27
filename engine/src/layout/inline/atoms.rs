use crate::contracts::{BoxNode, Error, FlowUnit};
use crate::layout::blocks::Collapse;

pub(super) struct LaidAtom {
    pub(super) units: Vec<FlowUnit>,
    pub(super) decorations: Vec<crate::layout::contracts::BoxPaint>,
    pub(super) height: f32,

    pub(super) baseline: f32,
}

pub(super) fn lay_atom(
    node: BoxNode,
    left: f32,
    width: f32,
    sink: &mut crate::layout::contracts::Sink<'_>,
) -> Result<LaidAtom, Error> {
    let mut units = crate::contracts::FlowUnits::new();
    let mut decorations = Vec::new();
    let mut cursor = 0.0_f32;
    let mut pending = Collapse::default();
    let mut local_sink = crate::layout::contracts::Sink {
        units: &mut units,
        usable: sink.usable,
        sheet: sink.sheet,
        measuring: sink.measuring,
        escaped: sink.escaped,
        overrun: sink.overrun,
        refitted: sink.refitted,
        limited: sink.limited,
        breaks: None,
        decorations: &mut decorations,
        ignored_borders: sink.ignored_borders,
        flattened: sink.flattened,
        unmeasured_baselines: sink.unmeasured_baselines,
        not_enclosing: sink.not_enclosing,
        trimmed_leading: sink.trimmed_leading,
        columns: sink.columns,
    };
    crate::layout::blocks::place(
        node,
        crate::contracts::UsableWidth::span(left, width)?,
        &mut cursor,
        &mut pending,
        &mut local_sink,
        crate::layout::contracts::OwnBorder::Emit,
    )?;
    pending.flush_into(&mut cursor);
    let baseline = units
        .fragments()
        .next()
        .map_or(cursor, |fragment| fragment.y.get());
    Ok(LaidAtom {
        units: units.take_units(),
        decorations,
        height: cursor,
        baseline,
    })
}
