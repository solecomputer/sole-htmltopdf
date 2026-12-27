use crate::contracts::{BorderEdges, Error, FlowUnits, Length, UsedShadow};

use super::Decoration;
use super::blocks::{Extent, begins_at};
use super::contracts::{BoxPaint, OwnBorder, RoundedBox, Sink};

const MOST_LAYERS: u8 = 8;

const STRENGTH_STEPS: f32 = 256.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Layer {
    pub(crate) grow: f32,
    pub(crate) strength: f32,
}

fn phi(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * (x.abs() / std::f32::consts::SQRT_2));
    let poly = t
        * (0.254_829_6
            + t * (-0.284_496_74 + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
    let erf = 1.0 - poly * (-(x * x) / 2.0).exp();
    if x >= 0.0 {
        f32::midpoint(1.0, erf)
    } else {
        0.5 * (1.0 - erf)
    }
}

#[must_use]
pub(crate) fn layers(shadow: &UsedShadow) -> Vec<Layer> {
    if shadow.blur <= 0.0 {
        return vec![Layer {
            grow: shadow.spread,
            strength: shadow.alpha,
        }];
    }

    let count = (1..=MOST_LAYERS)
        .find(|steps| f32::from(*steps) >= shadow.blur)
        .unwrap_or(MOST_LAYERS);
    let sigma = shadow.blur / 2.0;
    let mut out = Vec::with_capacity(usize::from(count));
    let mut below = 0.0_f32;
    for index in 0..count {
        let position = (f32::from(index) + 0.5) / f32::from(count);
        let distance = shadow.blur - 2.0 * shadow.blur * position;

        let covered = if index + 1 == count {
            shadow.alpha
        } else {
            shadow.alpha * (1.0 - phi(distance / sigma))
        };
        let strength = ((covered - below) / (1.0 - below)).max(0.0);
        let strength = (strength * STRENGTH_STEPS).round() / STRENGTH_STEPS;
        if strength > 0.0 {
            out.push(Layer {
                grow: shadow.spread + distance,
                strength,
            });
            below = below + strength * (1.0 - below);
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShadowRecord {
    frame: Decoration,
    rounded: Option<RoundedBox>,
    shadows: Vec<UsedShadow>,
}

impl ShadowRecord {
    pub(crate) fn new(
        frame: (Option<Length>, Length, Length, Length),
        rounded: Option<RoundedBox>,
        shadows: Vec<UsedShadow>,
        members: Vec<usize>,
        units: &FlowUnits,
    ) -> Result<Self, Error> {
        let (top, bottom, left, width) = frame;
        Ok(Self {
            frame: Decoration::new(
                top,
                bottom,
                left,
                width,
                BorderEdges::default(),
                members,
                units,
            )?,
            rounded,
            shadows,
        })
    }

    pub(crate) fn members(&self) -> &[usize] {
        self.frame.members()
    }

    pub(crate) fn rebased(
        self,
        offset: f32,
        members: &[usize],
        units: &FlowUnits,
    ) -> Result<Self, Error> {
        Ok(Self {
            frame: self.frame.rebased(offset, members, units)?,

            rounded: None,
            shadows: self.shadows,
        })
    }

    pub(crate) fn top(&self) -> f32 {
        self.frame.top().get()
    }

    pub(crate) fn bottom(&self) -> f32 {
        self.frame.top().get() + self.frame.height().get()
    }

    pub(crate) fn left(&self) -> f32 {
        self.frame.left().get()
    }

    pub(crate) fn width(&self) -> f32 {
        self.frame.width().get()
    }

    pub(crate) fn rounded(&self) -> Option<RoundedBox> {
        self.rounded
    }

    pub(crate) fn shadows(&self) -> &[UsedShadow] {
        &self.shadows
    }
}

pub(super) fn record(
    shadows: &[UsedShadow],
    first_own: usize,
    sink: &mut Sink<'_>,
    own: OwnBorder,
    extent: Extent,
) -> Result<(), Error> {
    if shadows.is_empty() || own == OwnBorder::CallerRecords {
        return Ok(());
    }
    let members: Vec<usize> = (extent.first_unit..sink.units.len()).collect();
    if members.is_empty() {
        sink.decorations.push(BoxPaint::ShadowLost(shadows.len()));
        return Ok(());
    }
    let rounded = sink
        .decorations
        .get(first_own..)
        .unwrap_or_default()
        .iter()
        .find_map(|paint| match paint {
            BoxPaint::Fill(fill) => fill.rounded(),
            BoxPaint::Border(border) => border.rounded(),
            BoxPaint::Outline(_)
            | BoxPaint::OutlineLost
            | BoxPaint::Shadow(_)
            | BoxPaint::ShadowLost(_) => None,
        });
    let inside = sink
        .decorations
        .get(extent.first_record..)
        .unwrap_or_default();
    let top = extent
        .top
        .unwrap_or_else(|| begins_at(sink.units, &extent, inside));
    match ShadowRecord::new(
        (
            Some(Length::try_new(top, "a shadow's top")?),
            Length::try_new(extent.bottom, "a shadow's bottom")?,
            Length::try_new(extent.left, "a shadow's left")?,
            Length::try_new(extent.width, "a shadow's width")?,
        ),
        rounded,
        shadows.to_vec(),
        members,
        sink.units,
    ) {
        Ok(record) => sink.decorations.push(BoxPaint::Shadow(record)),
        Err(Error::DecorationExtentDisagreesWithMembers { .. }) => {
            sink.decorations.push(BoxPaint::ShadowLost(shadows.len()));
        }
        Err(other) => return Err(other),
    }
    Ok(())
}
