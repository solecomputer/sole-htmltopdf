#![allow(clippy::float_cmp)]

use super::*;

fn length(value: f32) -> Length {
    Length::try_new(value, "test").expect("finite")
}

fn target() -> LinkTarget {
    let mut refusals = crate::contracts::LinkRefusals::default();
    LinkTarget::validate(
        "https://example.com/table",
        crate::contracts::LinkPolicy::External,
        &mut refusals,
    )
    .expect("valid")
}

fn linked_unit(top: f32, height: f32, link_top: f32) -> FlowUnit {
    let link = FlowLink::new(
        target(),
        length(2.0),
        length(link_top),
        length(10.0),
        length(5.0),
    )
    .expect("non-empty");
    FlowUnit::line_with_links(
        length(top),
        length(height),
        Band::Canvas,
        Vec::new(),
        vec![link],
    )
    .expect("unit")
}

#[test]
fn a_whole_row_consumes_and_rebases_its_cells_link_lane() {
    let row = FlowUnit::row(
        length(50.0),
        length(20.0),
        Band::Canvas,
        vec![CellFlow::new(vec![linked_unit(0.0, 20.0, 2.0)])],
    )
    .expect("row");
    assert_eq!(row.links.len(), 1);
    assert_eq!(row.links[0].y.get(), 52.0);
}

#[test]
fn a_sliced_cells_link_follows_its_accumulated_slack_reanchor() {
    let short_cell = CellFlow::new(vec![
        linked_unit(0.0, 30.0, 5.0),
        linked_unit(30.0, 30.0, 35.0),
    ]);
    let tall_cell = CellFlow::new(vec![linked_unit(0.0, 60.0, 5.0)]);
    let usable = crate::contracts::UsableHeight::new(
        crate::contracts::PageSize::try_new(100.0, 50.0).unwrap(),
        crate::contracts::Edges::zero(),
    )
    .unwrap();
    let RowOutcome::Sliced(sliced) = FlowUnit::row_slices(
        length(0.0),
        length(60.0),
        Band::Canvas,
        vec![short_cell, tall_cell],
        usable,
    )
    .expect("sliced") else {
        panic!("row must slice");
    };
    assert_eq!(sliced.slices.len(), 2);
    assert_eq!(sliced.slices[1].links.len(), 1);
    assert_eq!(sliced.slices[1].links[0].y.get(), 65.0);
}
