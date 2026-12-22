use crate::contracts::{Length, Scale};

pub(crate) fn to_physical(anchor: Length, layout: Length, output: Scale) -> f32 {
    if output == Scale::ONE {
        return layout.get();
    }
    anchor.get() + output.get() * (layout.get() - anchor.get())
}

pub(crate) fn to_physical_across(
    layout_origin: Length,
    origin: Length,
    layout: Length,
    output: Scale,
) -> f32 {
    if output == Scale::ONE && origin == layout_origin {
        return layout.get();
    }
    origin.get() + output.get() * (layout.get() - layout_origin.get())
}

pub(crate) fn scale_extent(extent: Length, output: Scale) -> f32 {
    output.get() * extent.get()
}
