use crate::contracts::{
    ClassFrame, ClassFrames, ClassMargins, Edges, Error, PageSize, RenderOptions, RenderingIntent,
    Scale,
};

fn layout_page_for(
    physical_page: PageSize,
    margin: Edges,
    output: Scale,
) -> Result<PageSize, Error> {
    let scale = output.get();

    let horizontal = margin.left.get() + margin.right.get();
    let vertical = margin.top.get() + margin.bottom.get();

    let layout_width = horizontal + (physical_page.width().get() - horizontal) / scale;
    let layout_height = vertical + (physical_page.height().get() - vertical) / scale;

    PageSize::try_new(layout_width, layout_height)
}

#[must_use = "the resolved intent is the geometry the pipeline executes"]
pub(crate) fn resolve_frames(
    options: &RenderOptions,
    physical_page: PageSize,
    margins: ClassMargins,
) -> Result<RenderingIntent, Error> {
    let margin = margins.base;

    crate::contracts::UsableHeight::new(physical_page, margin)?;
    let physical_usable_width = crate::contracts::UsableWidth::new(physical_page, margin)?;

    let contributed = crate::emulation::shrink_factor(options)?;
    let factor = match contributed {
        Some(shrink) => options.zoom.get() * shrink.get(),
        None => options.zoom.get(),
    };

    #[allow(clippy::float_cmp)]
    let is_identity = factor == 1.0;
    if is_identity {
        let frames = class_frames(physical_page, margins, None)?;
        return Ok(RenderingIntent {
            layout_page: physical_page,
            layout_margin: margin,
            physical_page,
            output: Scale::ONE,
            usable_height: frames.shortest(),
            usable_width: physical_usable_width,
            frames,
        });
    }

    enlarge(physical_page, margins, Scale::try_new(factor)?)
}

fn class_frames(
    physical_page: PageSize,
    margins: ClassMargins,
    output: Option<Scale>,
) -> Result<ClassFrames, Error> {
    Ok(ClassFrames::new(
        class_frame(physical_page, margins.first, output)?,
        class_frame(physical_page, margins.left, output)?,
        class_frame(physical_page, margins.right, output)?,
    ))
}

fn class_frame(
    physical_page: PageSize,
    margin: Edges,
    output: Option<Scale>,
) -> Result<ClassFrame, Error> {
    let layout_page = match output {
        None => physical_page,
        Some(scale) => layout_page_for(physical_page, margin, scale)?,
    };
    Ok(ClassFrame::new(
        margin,
        crate::contracts::UsableHeight::new(layout_page, margin)?,
    ))
}

fn enlarge(
    physical_page: PageSize,
    margins: ClassMargins,
    output: Scale,
) -> Result<RenderingIntent, Error> {
    let margin = margins.base;
    let layout_page = layout_page_for(physical_page, margin, output)?;
    let frames = class_frames(physical_page, margins, Some(output))?;

    Ok(RenderingIntent {
        layout_page,
        layout_margin: margin,
        physical_page,
        output,

        usable_height: frames.shortest(),
        frames,

        usable_width: crate::contracts::UsableWidth::new(layout_page, margin)?,
    })
}

#[must_use = "the drawing decision is what the cascade is told"]
pub(crate) fn svg_drawing(options: &RenderOptions) -> crate::contracts::SvgDrawing {
    crate::emulation::svg_drawing(&options.mode)
}

#[must_use = "the box-width decision is what the cascade is told"]
pub(crate) fn box_width_rules(options: &RenderOptions) -> crate::contracts::BoxWidthRules {
    crate::emulation::box_width_rules(&options.mode)
}

#[must_use = "the column-gap decision is what the cascade is told"]
pub(crate) fn percent_column_gaps(options: &RenderOptions) -> crate::contracts::PercentColumnGaps {
    crate::emulation::percent_column_gaps(&options.mode)
}

#[must_use = "the presentational-hint decision is what the cascade is told"]
pub(crate) fn presentational_hint_rules(
    options: &RenderOptions,
) -> crate::contracts::PresentationalHintRules {
    crate::emulation::presentational_hint_rules(&options.mode)
}

#[must_use = "the table-height decision is what the cascade is told"]
pub(crate) fn table_height_rules(options: &RenderOptions) -> crate::contracts::TableHeightRules {
    crate::emulation::table_height_rules(&options.mode)
}

#[must_use = "the modern-sheet decision is what the cascade is told"]
pub(crate) fn modern_sheet_rules(options: &RenderOptions) -> crate::contracts::ModernSheetRules {
    crate::emulation::modern_sheet_rules(&options.mode)
}
