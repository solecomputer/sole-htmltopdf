use crate::contracts::{
    Error, PercentColumnGaps, RenderMode, RenderOptions, Scale, SmartShrinking, SvgDrawing,
};

const SMART_SHRINK_SCALE: f32 = 0.800_223;

#[must_use = "the contributed factor is the whole answer; dropping it silently renders unscaled"]
pub(crate) fn shrink_factor(options: &RenderOptions) -> Result<Option<Scale>, Error> {
    let shrink = match &options.mode {
        RenderMode::Modern => SmartShrinking::Off,
        RenderMode::Wkhtmltopdf0126(bundle) => bundle.smart_shrinking(),
    };

    match shrink {
        SmartShrinking::Off => Ok(None),
        SmartShrinking::On => Ok(Some(Scale::try_new(SMART_SHRINK_SCALE)?)),
    }
}

pub(crate) fn svg_drawing(mode: &RenderMode) -> SvgDrawing {
    match mode {
        RenderMode::Modern => SvgDrawing::Drawn,
        RenderMode::Wkhtmltopdf0126(_) => SvgDrawing::Undrawn,
    }
}

pub(crate) fn percent_column_gaps(mode: &RenderMode) -> PercentColumnGaps {
    match mode {
        RenderMode::Modern => PercentColumnGaps::Admitted,
        RenderMode::Wkhtmltopdf0126(_) => PercentColumnGaps::Refused,
    }
}

pub(crate) fn box_width_rules(mode: &RenderMode) -> crate::contracts::BoxWidthRules {
    match mode {
        RenderMode::Modern => crate::contracts::BoxWidthRules::Admitted,
        RenderMode::Wkhtmltopdf0126(_) => crate::contracts::BoxWidthRules::Refused,
    }
}

pub(crate) fn presentational_hint_rules(
    mode: &RenderMode,
) -> crate::contracts::PresentationalHintRules {
    match mode {
        RenderMode::Modern => crate::contracts::PresentationalHintRules::Admitted,
        RenderMode::Wkhtmltopdf0126(_) => crate::contracts::PresentationalHintRules::Refused,
    }
}

pub(crate) fn modern_sheet_rules(mode: &RenderMode) -> crate::contracts::ModernSheetRules {
    match mode {
        RenderMode::Modern => crate::contracts::ModernSheetRules::Admitted,
        RenderMode::Wkhtmltopdf0126(_) => crate::contracts::ModernSheetRules::Refused,
    }
}

pub(crate) fn table_height_rules(mode: &RenderMode) -> crate::contracts::TableHeightRules {
    match mode {
        RenderMode::Modern => crate::contracts::TableHeightRules::Admitted,
        RenderMode::Wkhtmltopdf0126(_) => crate::contracts::TableHeightRules::Refused,
    }
}
