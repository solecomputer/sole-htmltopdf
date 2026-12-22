use super::*;

#[test]
fn a_line_baseline_moves_with_its_unit_when_the_unit_is_rebased() {
    
    
    let line = FlowUnit::line(
        Length::try_new(10.0, "test").expect("finite"),
        Length::try_new(12.0, "test").expect("finite"),
        Band::Canvas,
        Vec::new(),
    )
    .expect("a line")
    .with_baseline(Some(Length::try_new(20.0, "test").expect("finite")));
    let moved = line.rebased(5.0).expect("a moved line");
    assert!(
        matches!(moved.baseline(), Some(baseline) if (baseline.get() - 25.0).abs() < 0.01),
        "{:?}",
        moved.baseline()
    );
}

#[test]
fn translation_moves_every_fragment_link_and_inherited_band_of_a_unit() {
    
    
    
    
    let fragment = FlowFragment {
        text: "x".to_owned(),
        x: Length::try_new(5.0, "test").expect("finite"),
        y: Length::try_new(20.0, "test").expect("finite"),
        line_height: Length::try_new(12.0, "test").expect("finite"),
        font_size: crate::contracts::FontSize::try_new(10.0).expect("a size"),
        face: crate::metrics::Face::TimesRoman,
        positioned: None,
        colour: crate::contracts::Rgb::BLACK,
        rules: None,
    };
    let link = FlowLink {
        target: crate::contracts::LinkTarget::External(std::sync::Arc::from(
            "https://example.test",
        )),
        x: Length::try_new(6.0, "test").expect("finite"),
        y: Length::try_new(21.0, "test").expect("finite"),
        width: Length::try_new(3.0, "test").expect("finite"),
        height: Length::try_new(4.0, "test").expect("finite"),
    };
    let inherited = FlowBand {
        top: Length::try_new(2.0, "test").expect("finite"),
        height: Length::try_new(30.0, "test").expect("finite"),
        left: Length::try_new(7.0, "test").expect("finite"),
        width: Length::try_new(40.0, "test").expect("finite"),
        colour: crate::contracts::Rgb::BLACK,
    };
    let unit = FlowUnit::new(
        UnitKind::Line,
        Length::try_new(10.0, "test").expect("finite"),
        Length::try_new(12.0, "test").expect("finite"),
        Band::Canvas,
        vec![inherited],
        UnitContents {
            fragments: vec![fragment],
            images: Vec::new(),
            vectors: Vec::new(),
            links: vec![link],
            marks: Vec::new(),
        },
    )
    .expect("a unit");
    let moved = unit.translated(50.0, 5.0).expect("a moved unit");
    assert!(
        (moved.top().get() - 15.0).abs() < 0.01,
        "top: {:?}",
        moved.top()
    );
    let fragment = moved.fragments().first().expect("the fragment");
    assert!(
        (fragment.x.get() - 55.0).abs() < 0.01 && (fragment.y.get() - 25.0).abs() < 0.01,
        "fragment: ({}, {})",
        fragment.x.get(),
        fragment.y.get()
    );
    let link = moved.links.first().expect("the link");
    assert!(
        (link.x.get() - 56.0).abs() < 0.01 && (link.y.get() - 26.0).abs() < 0.01,
        "link: ({}, {})",
        link.x.get(),
        link.y.get()
    );
    let band = moved.nested.first().expect("the inherited band");
    assert!(
        (band.top.get() - 7.0).abs() < 0.01 && (band.left.get() - 57.0).abs() < 0.01,
        "inherited band: top {} left {}",
        band.top.get(),
        band.left.get()
    );
}

#[test]
fn a_translated_unit_moves_its_band_image_and_baseline_together() {
    
    
    
    let line = FlowUnit::line(
        Length::try_new(10.0, "test").expect("finite"),
        Length::try_new(12.0, "test").expect("finite"),
        Band::Painted {
            colour: crate::contracts::Rgb::BLACK,
            left: Length::try_new(5.0, "test").expect("finite"),
            width: Length::try_new(100.0, "test").expect("finite"),
        },
        Vec::new(),
    )
    .expect("a line")
    .with_baseline(Some(Length::try_new(20.0, "test").expect("finite")))
    .with_images(vec![FlowImage {
        asset: 0,
        x: Length::try_new(5.0, "test").expect("finite"),
        y: Length::try_new(10.0, "test").expect("finite"),
        width: Length::try_new(3.0, "test").expect("finite"),
        height: Length::try_new(4.0, "test").expect("finite"),
    }]);
    let moved = line.translated(50.0, 5.0).expect("a moved line");
    assert!(
        matches!(moved.band(), Band::Painted { left, .. } if (left.get() - 55.0).abs() < 0.01),
        "the painted band moves across: {:?}",
        moved.band()
    );
    assert!(
        matches!(moved.baseline(), Some(baseline) if (baseline.get() - 25.0).abs() < 0.01),
        "{:?}",
        moved.baseline()
    );
    assert!(
        (moved.images[0].x.get() - 55.0).abs() < 0.01
            && (moved.images[0].y.get() - 15.0).abs() < 0.01,
        "the image moves across and down with its line"
    );
    assert!((moved.top().get() - 15.0).abs() < 0.01);
}
