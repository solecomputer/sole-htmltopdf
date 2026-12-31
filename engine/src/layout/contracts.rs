use crate::contracts::{BorderEdges, Error, FlowUnits, Length};

#[derive(Default)]
pub(crate) struct ScratchTallies {
    units: FlowUnits,
    escaped: Escapes,
    overrun: LineOverruns,
    refitted: (usize, f32),
    limited: crate::contracts::ShortestLimits,
    decorations: Vec<crate::layout::BoxPaint>,
    ignored_borders: usize,
    flattened: bool,
    columns: ColumnLosses,
    unmeasured_baselines: usize,
    not_enclosing: usize,
    trimmed_leading: (usize, f32),
}

impl ScratchTallies {
    pub(crate) fn sink(
        &mut self,
        usable: crate::contracts::UsableHeight,
        sheet: crate::contracts::UsableWidth,
    ) -> Sink<'_> {
        Sink {
            units: &mut self.units,
            usable,
            sheet,
            measuring: true,
            escaped: &mut self.escaped,
            overrun: &mut self.overrun,
            refitted: &mut self.refitted,
            limited: &mut self.limited,
            breaks: None,
            decorations: &mut self.decorations,
            ignored_borders: &mut self.ignored_borders,
            flattened: &mut self.flattened,
            columns: &mut self.columns,
            unmeasured_baselines: &mut self.unmeasured_baselines,
            not_enclosing: &mut self.not_enclosing,
            trimmed_leading: &mut self.trimmed_leading,
        }
    }
}

pub(crate) struct Sink<'a> {
    pub(crate) units: &'a mut FlowUnits,

    pub(crate) usable: crate::contracts::UsableHeight,

    pub(crate) sheet: crate::contracts::UsableWidth,

    pub(crate) escaped: &'a mut Escapes,

    pub(crate) overrun: &'a mut LineOverruns,

    pub(crate) refitted: &'a mut (usize, f32),

    pub(crate) limited: &'a mut crate::contracts::ShortestLimits,

    pub(crate) breaks: Option<&'a mut Breaks>,

    pub(crate) measuring: bool,

    pub(crate) decorations: &'a mut Vec<BoxPaint>,

    pub(crate) ignored_borders: &'a mut usize,

    pub(crate) flattened: &'a mut bool,

    pub(crate) columns: &'a mut ColumnLosses,

    pub(crate) unmeasured_baselines: &'a mut usize,

    pub(crate) not_enclosing: &'a mut usize,

    pub(crate) trimmed_leading: &'a mut (usize, f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ForcedBreak {
    pub(crate) unit: usize,
    pub(crate) top: f32,
    pub(crate) side: Option<crate::contracts::PageSide>,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Breaks {
    pub(crate) points: Vec<ForcedBreak>,

    pub(crate) first_side: Option<crate::contracts::PageSide>,

    pub(crate) applied: usize,

    pub(crate) superseded: usize,

    pub(crate) unfollowed_sides: usize,

    pub(crate) ignored: usize,

    pub(crate) keeps: super::keeps::Keeps,

    pub(crate) avoided: std::collections::BTreeSet<usize>,
}

impl Sink<'_> {
    pub(crate) fn request_break(
        &mut self,
        kind: crate::contracts::PageBreak,
        cursor: &mut f32,
        pending: &mut super::blocks::Collapse,
    ) {
        let unit = self.units.len();
        let Some(breaks) = self.breaks.as_deref_mut() else {
            return;
        };
        let side = match kind {
            crate::contracts::PageBreak::Auto => return,
            crate::contracts::PageBreak::Avoid => {
                if unit > 0 {
                    breaks.avoided.insert(unit);
                }
                return;
            }
            crate::contracts::PageBreak::Page => None,
            crate::contracts::PageBreak::Sided(side) => Some(side),
        };
        breaks.applied = breaks.applied.saturating_add(1);
        if unit == 0 {
            if side.is_some() {
                breaks.first_side = merged_side(breaks.first_side, side, &mut breaks.superseded);
            }
            return;
        }
        pending.flush_into(cursor);
        let earlier = breaks
            .points
            .last()
            .filter(|last| last.unit == unit)
            .copied();
        let side = merged_side(
            earlier.and_then(|last| last.side),
            side,
            &mut breaks.superseded,
        );
        if earlier.is_some() {
            breaks.points.pop();
        }
        breaks.points.push(ForcedBreak {
            unit,
            top: *cursor,
            side,
        });
    }
}

fn merged_side(
    earlier: Option<crate::contracts::PageSide>,
    later: Option<crate::contracts::PageSide>,
    superseded: &mut usize,
) -> Option<crate::contracts::PageSide> {
    match (earlier, later) {
        (Some(earlier), Some(later)) => {
            if earlier != later {
                *superseded = superseded.saturating_add(1);
            }
            Some(later)
        }
        (earlier, later) => later.or(earlier),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnBorder {
    Emit,

    CallerRecords,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Decoration {
    top: Length,
    height: Length,
    left: Length,
    width: Length,
    border: BorderEdges,

    members: Vec<usize>,

    rounded: Option<RoundedBox>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Backdrop {
    top: Length,
    height: Length,
    left: Length,
    width: Length,
    paint: FillPaint,

    members: Vec<usize>,

    rounded: Option<RoundedBox>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RoundedBox {
    id: usize,
    radii: crate::contracts::UsedRadii,
    top: f32,
    bottom: f32,
}

impl RoundedBox {
    pub(crate) fn new(
        id: usize,
        radii: crate::contracts::UsedRadii,
        top: f32,
        bottom: f32,
    ) -> Self {
        Self {
            id,
            radii,
            top,
            bottom,
        }
    }

    pub(crate) fn id(&self) -> usize {
        self.id
    }

    pub(crate) fn radii(&self) -> crate::contracts::UsedRadii {
        self.radii
    }

    pub(crate) fn sits_in(&self, window_top: f32, next_top: Option<f32>, floor: f32) -> bool {
        self.top >= window_top - COORDINATE_TOLERANCE
            && self.bottom <= floor + COORDINATE_TOLERANCE
            && next_top.is_none_or(|next| self.bottom <= next + COORDINATE_TOLERANCE)
    }
}

impl Backdrop {
    #[must_use]
    pub(crate) fn rounded_as(self, rounded: RoundedBox) -> Self {
        Self {
            rounded: Some(rounded),
            ..self
        }
    }

    pub(crate) fn rounded(&self) -> Option<RoundedBox> {
        self.rounded
    }

    pub(crate) fn new(
        top: Length,
        bottom: Length,
        left: Length,
        width: Length,
        paint: FillPaint,
        members: Vec<usize>,
    ) -> Result<Self, Error> {
        if members.is_empty() {
            return Err(Error::DecorationWithoutMembers);
        }
        let height = Length::try_new((bottom.get() - top.get()).max(0.0), "a backdrop's height")?;
        Ok(Self {
            top,
            height,
            left,
            width,
            paint,
            members,
            rounded: None,
        })
    }

    pub(crate) fn top(&self) -> Length {
        self.top
    }

    pub(crate) fn height(&self) -> Length {
        self.height
    }

    pub(crate) fn left(&self) -> Length {
        self.left
    }

    pub(crate) fn width(&self) -> Length {
        self.width
    }

    pub(crate) fn paint(&self) -> FillPaint {
        self.paint
    }

    pub(crate) fn members(&self) -> &[usize] {
        &self.members
    }

    pub(crate) fn rebased(self, offset: f32, members: &[usize]) -> Result<Self, Error> {
        if members.is_empty() {
            return Err(Error::DecorationWithoutMembers);
        }
        let top = Length::try_new(self.top.get() + offset, "rebasing a backdrop")?;
        Ok(Self {
            top,
            height: self.height,
            left: self.left,
            width: self.width,
            paint: self.paint,
            members: members.to_vec(),

            rounded: None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FillPaint {
    Solid(crate::contracts::Rgb),
    Radial(crate::contracts::Radial, crate::contracts::BorderEdges),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BoxPaint {
    Border(Decoration),

    Fill(Backdrop),

    Outline(super::box_outline::OutlineRecord),

    OutlineLost,

    Shadow(super::box_shadow::ShadowRecord),

    ShadowLost(usize),
}

impl BoxPaint {
    #[must_use]
    pub(crate) fn members(&self) -> &[usize] {
        match self {
            Self::Border(decoration) => decoration.members(),
            Self::Fill(backdrop) => backdrop.members(),
            Self::Outline(record) => record.members(),
            Self::OutlineLost | Self::ShadowLost(_) => &[],
            Self::Shadow(record) => record.members(),
        }
    }

    #[must_use]
    pub(crate) fn vertical(&self) -> Option<(f32, f32)> {
        match self {
            Self::Border(decoration) => Some((
                decoration.top().get(),
                decoration.top().get() + decoration.height().get(),
            )),
            Self::Fill(backdrop) => Some((
                backdrop.top().get(),
                backdrop.top().get() + backdrop.height().get(),
            )),
            Self::Outline(_) | Self::OutlineLost | Self::Shadow(_) | Self::ShadowLost(_) => None,
        }
    }

    pub(crate) fn rebased(
        self,
        offset: f32,
        members: &[usize],
        units: &FlowUnits,
    ) -> Result<Self, Error> {
        match self {
            Self::Border(decoration) => {
                decoration.rebased(offset, members, units).map(Self::Border)
            }
            Self::Fill(backdrop) => backdrop.rebased(offset, members).map(Self::Fill),

            Self::Outline(record) => match record.rebased(offset, members, units) {
                Ok(moved) => Ok(Self::Outline(moved)),
                Err(Error::DecorationExtentDisagreesWithMembers { .. }) => Ok(Self::OutlineLost),
                Err(other) => Err(other),
            },
            Self::OutlineLost => Ok(Self::OutlineLost),
            Self::Shadow(record) => {
                let cast = record.shadows().len();
                match record.rebased(offset, members, units) {
                    Ok(moved) => Ok(Self::Shadow(moved)),
                    Err(Error::DecorationExtentDisagreesWithMembers { .. }) => {
                        Ok(Self::ShadowLost(cast))
                    }
                    Err(other) => Err(other),
                }
            }
            Self::ShadowLost(count) => Ok(Self::ShadowLost(count)),
        }
    }
}

const COORDINATE_TOLERANCE: f32 = 0.01;

impl Decoration {
    #[must_use]
    pub(crate) fn rounded_as(self, rounded: RoundedBox) -> Self {
        Self {
            rounded: Some(rounded),
            ..self
        }
    }

    pub(crate) fn rounded(&self) -> Option<RoundedBox> {
        self.rounded
    }

    pub(crate) fn new(
        top: Option<Length>,
        bottom: Length,
        left: Length,
        width: Length,
        border: BorderEdges,
        members: Vec<usize>,
        units: &FlowUnits,
    ) -> Result<Self, Error> {
        if members.is_empty() {
            return Err(Error::DecorationWithoutMembers);
        }

        let mut span: Option<(f32, f32)> = None;
        for member in &members {
            let Some(unit) = units.as_slice().get(*member) else {
                return Err(Error::DecorationExtentDisagreesWithMembers {
                    top: top.unwrap_or(bottom).get(),
                    bottom: bottom.get(),
                    span_top: f32::NAN,
                    span_bottom: f32::NAN,
                });
            };
            let (unit_top, unit_bottom) =
                (unit.top().get(), unit.top().get() + unit.height().get());
            span = Some(match span {
                None => (unit_top, unit_bottom),
                Some((lowest, highest)) => (lowest.min(unit_top), highest.max(unit_bottom)),
            });
        }
        let (span_top, span_bottom) = span.unwrap_or((bottom.get(), bottom.get()));

        let top = match top {
            Some(given) => given,
            None => Length::try_new(span_top, "a decoration's top")?,
        };
        let height = Length::try_new(bottom.get() - top.get(), "a decoration's height")?;

        if top.get() > span_top + COORDINATE_TOLERANCE
            || bottom.get() < span_bottom - COORDINATE_TOLERANCE
        {
            return Err(Error::DecorationExtentDisagreesWithMembers {
                top: top.get(),
                bottom: bottom.get(),
                span_top,
                span_bottom,
            });
        }
        Ok(Self {
            top,
            height,
            left,
            width,
            border,
            members,
            rounded: None,
        })
    }

    pub(crate) const fn top(&self) -> Length {
        self.top
    }

    pub(crate) const fn height(&self) -> Length {
        self.height
    }

    pub(crate) const fn left(&self) -> Length {
        self.left
    }

    pub(crate) const fn width(&self) -> Length {
        self.width
    }

    pub(crate) const fn border(&self) -> BorderEdges {
        self.border
    }

    pub(crate) fn members(&self) -> &[usize] {
        &self.members
    }

    pub(crate) fn rebased(
        self,
        offset: f32,
        members: &[usize],
        units: &FlowUnits,
    ) -> Result<Self, Error> {
        let top = Length::try_new(
            self.top.get() + offset,
            "rebasing a decoration into its row",
        )?;
        let bottom = top.get() + self.height.get();

        let (band_top, band_bottom) = members.iter().fold(
            (f32::INFINITY, f32::NEG_INFINITY),
            |(lo, hi), index| match units.as_slice().get(*index) {
                Some(unit) => (
                    lo.min(unit.top().get()),
                    hi.max(unit.top().get() + unit.height().get()),
                ),
                None => (f32::NAN, f32::NAN),
            },
        );
        if !(top.get() >= band_top - COORDINATE_TOLERANCE
            && bottom <= band_bottom + COORDINATE_TOLERANCE)
        {
            return Err(Error::DecorationExtentDisagreesWithMembers {
                top: top.get(),
                bottom,
                span_top: band_top,
                span_bottom: band_bottom,
            });
        }
        Ok(Self {
            top,
            members: members.to_vec(),
            rounded: None,
            ..self
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum EscapeCause {
    DeclaredWidth,

    Displacement,

    #[default]
    Solved,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Overshoot {
    pub(crate) distance: f32,
    pub(crate) edge: crate::contracts::SheetEdge,
    pub(crate) cause: EscapeCause,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct BoxReach {
    left: f32,
    right: f32,
    declared: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ColumnLosses {
    pub(crate) narrow: usize,

    pub(crate) borders: usize,

    pub(crate) unfilled: usize,

    pub(crate) unbalanced: usize,

    pub(crate) nested: usize,

    pub(crate) nested_gaps: usize,

    pub(crate) width_clamped: usize,
}

impl ColumnLosses {
    pub(crate) fn warnings(self) -> Vec<crate::contracts::Warning> {
        use crate::contracts::Warning;
        let mut warnings = Vec::new();
        if self.narrow > 0 {
            warnings.push(Warning::ColumnsTooNarrow { count: self.narrow });
        }
        if self.borders > 0 {
            warnings.push(Warning::ColumnBordersNotDrawn {
                count: self.borders,
            });
        }
        if self.unfilled > 0 {
            warnings.push(Warning::ColumnsUnfilled {
                count: self.unfilled,
            });
        }
        if self.nested > 0 {
            warnings.push(Warning::ColumnsNested { count: self.nested });
        }
        if self.nested_gaps > 0 {
            warnings.push(Warning::ColumnGapsNested {
                count: self.nested_gaps,
            });
        }
        if self.width_clamped > 0 {
            warnings.push(Warning::ColumnWidthClamped {
                count: self.width_clamped,
            });
        }
        if self.unbalanced > 0 {
            warnings.push(Warning::ColumnsUnbalanced {
                count: self.unbalanced,
            });
        }
        warnings
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Escapes {
    reaches: Vec<BoxReach>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct JudgedEscapes {
    pub(crate) count: usize,
    pub(crate) worst: Overshoot,
}

impl Escapes {
    pub(crate) fn record(
        &mut self,
        painted_left: f32,
        painted_right: f32,
        widest: crate::contracts::UsableWidth,
        declared: bool,
    ) {
        if overshoot_of(painted_left, painted_right, widest, declared).is_some() {
            self.reaches.push(BoxReach {
                left: painted_left,
                right: painted_right,
                declared,
            });
        }
    }

    pub(crate) fn judged(&self, paper: crate::contracts::UsableWidth) -> Option<JudgedEscapes> {
        let mut judged: Option<JudgedEscapes> = None;
        for reach in &self.reaches {
            let Some(over) = overshoot_of(reach.left, reach.right, paper, reach.declared) else {
                continue;
            };
            judged = Some(match judged {
                None => JudgedEscapes {
                    count: 1,
                    worst: over,
                },
                Some(tally) => JudgedEscapes {
                    count: tally.count.saturating_add(1),

                    worst: if over.distance > tally.worst.distance {
                        over
                    } else {
                        tally.worst
                    },
                },
            });
        }
        judged
    }
}

fn overshoot_of(
    painted_left: f32,
    painted_right: f32,
    sheet: crate::contracts::UsableWidth,
    declared: bool,
) -> Option<Overshoot> {
    let past_left = sheet.left() - painted_left;
    let past_right = painted_right - sheet.right();
    if past_left <= 0.0 && past_right <= 0.0 {
        return None;
    }

    let cause = if past_left > 0.0 {
        EscapeCause::Displacement
    } else if declared {
        EscapeCause::DeclaredWidth
    } else {
        EscapeCause::Solved
    };

    let (distance, edge) = if past_left >= past_right {
        (past_left, crate::contracts::SheetEdge::Left)
    } else {
        (past_right, crate::contracts::SheetEdge::Right)
    };
    Some(Overshoot {
        distance,
        edge,
        cause,
    })
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct LineOverruns {
    advances: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct JudgedOverruns {
    pub(crate) count: usize,
    pub(crate) worst: f32,
}

impl LineOverruns {
    pub(crate) fn record(&mut self, left: f32, right: f32, widest: crate::contracts::UsableWidth) {
        if past_distance(left, right, widest).is_some() {
            self.advances.push((left, right));
        }
    }

    pub(crate) fn judged(&self, paper: crate::contracts::UsableWidth) -> Option<JudgedOverruns> {
        let mut judged: Option<JudgedOverruns> = None;
        for &(left, right) in &self.advances {
            let Some(distance) = past_distance(left, right, paper) else {
                continue;
            };
            judged = Some(match judged {
                None => JudgedOverruns {
                    count: 1,
                    worst: distance,
                },
                Some(tally) => JudgedOverruns {
                    count: tally.count.saturating_add(1),
                    worst: tally.worst.max(distance),
                },
            });
        }
        judged
    }
}

fn past_distance(left: f32, right: f32, sheet: crate::contracts::UsableWidth) -> Option<f32> {
    let worst = (right - sheet.right()).max(sheet.left() - left);
    (worst > 0.0).then_some(worst)
}
