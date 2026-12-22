use crate::contracts::PositionedGlyph;
use read_fonts::tables::glyf::{
    Anchor, Component, CompositeGlyphFlags, Glyph, PointFlags, SimpleGlyph,
};
use read_fonts::{FontData, FontRead, TableProvider};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub(crate) struct SelectionBounds {
    above: f32,
    below: f32,
    left: f32,
    right: f32,
}

impl SelectionBounds {
    #[must_use]
    pub(crate) fn try_new(above: f32, below: f32, left: f32, right: f32) -> Option<Self> {
        (above.is_finite()
            && below.is_finite()
            && above >= 0.0
            && below >= 0.0
            && left.is_finite()
            && right.is_finite()
            && left <= 0.0
            && right >= 0.0)
            .then_some(Self {
                above,
                below,
                left,
                right,
            })
    }

    #[must_use]
    pub(crate) fn left(&self) -> f32 {
        self.left
    }

    #[must_use]
    pub(crate) fn right(&self) -> f32 {
        self.right
    }

    #[must_use]
    pub(crate) fn above(&self) -> f32 {
        self.above
    }

    #[must_use]
    pub(crate) fn below(&self) -> f32 {
        self.below
    }
}

#[derive(Debug, Clone, Copy)]
struct Interval {
    lo: f32,
    hi: f32,
}

impl Interval {
    #[must_use]
    fn new(lo: f32, hi: f32) -> Option<Self> {
        (lo.is_finite() && hi.is_finite() && lo <= hi).then_some(Self { lo, hi })
    }

    #[must_use]
    fn exact(value: f32) -> Option<Self> {
        Self::new(value, value)
    }

    #[must_use]
    fn add(self, rhs: Self) -> Option<Self> {
        Self::new((self.lo + rhs.lo).next_down(), (self.hi + rhs.hi).next_up())
    }

    #[must_use]
    fn subtract(self, rhs: Self) -> Option<Self> {
        Self::new((self.lo - rhs.hi).next_down(), (self.hi - rhs.lo).next_up())
    }

    #[must_use]
    fn multiply(self, factor: f32) -> Option<Self> {
        let a = self.lo * factor;
        let b = self.hi * factor;
        Self::new(a.min(b).next_down(), a.max(b).next_up())
    }

    #[must_use]
    fn union(self, rhs: Self) -> Option<Self> {
        Self::new(self.lo.min(rhs.lo), self.hi.max(rhs.hi))
    }
}

#[derive(Debug, Clone, Copy)]
struct Point {
    x: Interval,
    y: Interval,
}

impl Point {
    #[must_use]
    fn integers(x: i16, y: i16) -> Option<Self> {
        Some(Self {
            x: Interval::exact(f32::from(x))?,
            y: Interval::exact(f32::from(y))?,
        })
    }

    #[must_use]
    fn transformed(self, component: &Component) -> Option<Self> {
        let t = component.transform;
        Some(Self {
            x: self
                .x
                .multiply(t.xx.to_f32())?
                .add(self.y.multiply(t.xy.to_f32())?)?,
            y: self
                .x
                .multiply(t.yx.to_f32())?
                .add(self.y.multiply(t.yy.to_f32())?)?,
        })
    }

    #[must_use]
    fn translated(self, offset: Self) -> Option<Self> {
        Some(Self {
            x: self.x.add(offset.x)?,
            y: self.y.add(offset.y)?,
        })
    }
}

#[derive(Debug)]
struct Outline {
    points: Vec<Point>,
    vertical: Option<Interval>,
    horizontal: Option<Interval>,
}

impl Outline {
    #[must_use]
    fn from_points(points: Vec<Point>) -> Self {
        let vertical = points.iter().map(|p| p.y).reduce(|a, b| Interval {
            lo: a.lo.min(b.lo),
            hi: a.hi.max(b.hi),
        });
        let horizontal = points.iter().map(|p| p.x).reduce(|a, b| Interval {
            lo: a.lo.min(b.lo),
            hi: a.hi.max(b.hi),
        });
        Self {
            points,
            vertical,
            horizontal,
        }
    }
}

#[derive(Debug)]
enum Task {
    Enter(u16),
    Finish(u16, Vec<Component>),
}

#[must_use]
pub(crate) fn expands_within(bytes: &[u8], capacity: u64) -> bool {
    let Ok(font) = read_fonts::FontRef::new(bytes) else {
        return false;
    };
    let (Ok(glyf), Ok(loca), Ok(maxp)) = (font.glyf(), font.loca(None), font.maxp()) else {
        return false;
    };
    let data = glyf.offset_data().as_bytes();
    let raw = |id: u16| {
        let index = usize::from(id);
        let start = usize::try_from(loca.get_raw(index)?).ok()?;
        let end = usize::try_from(loca.get_raw(index.checked_add(1)?)?).ok()?;
        data.get(start..end)
    };
    decoded(0..maxp.num_glyphs(), raw, capacity).is_some()
}

#[must_use]
pub(crate) fn selection_bounds(
    bytes: &[u8],
    glyphs: &[PositionedGlyph],
    scale: f32,
    cell: &SelectionBounds,
    capacity: u64,
) -> Option<SelectionBounds> {
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let font = read_fonts::FontRef::new(bytes).ok()?;
    let glyf = font.glyf().ok()?;
    let loca = font.loca(None).ok()?;
    let data = glyf.offset_data().as_bytes();
    let raw = |id: u16| {
        let index = usize::from(id);
        let start = usize::try_from(loca.get_raw(index)?).ok()?;
        let end = usize::try_from(loca.get_raw(index.checked_add(1)?)?).ok()?;
        data.get(start..end)
    };
    let outlines = decoded(glyphs.iter().map(|g| g.id), raw, capacity)?;
    let mut above = cell.above;
    let mut below = cell.below;
    let mut pen = 0.0_f32;
    let mut horizontal = Interval::new(cell.left, cell.right)?;
    for glyph in glyphs {
        if !glyph.y_offset.is_finite()
            || !glyph.x_offset.is_finite()
            || !glyph.x_advance.is_finite()
        {
            return None;
        }
        let outline = outlines.get(&glyph.id)?;
        if let Some(bounds) = outline.horizontal {
            horizontal = horizontal.union(
                bounds
                    .multiply(scale)?
                    .add(Interval::exact(glyph.x_offset)?)?
                    .add(Interval::exact(pen)?)?,
            )?;
        }

        pen += glyph.x_advance;
        horizontal = horizontal.union(Interval::exact(pen)?)?;
        if let Some(vertical) = outline.vertical {
            let positioned = vertical
                .multiply(scale)?
                .add(Interval::exact(glyph.y_offset)?)?;
            above = above.max(positioned.hi);
            below = below.max(-positioned.lo);
        }
    }
    SelectionBounds::try_new(above, below, horizontal.lo.min(0.0), horizontal.hi.max(0.0))
}

#[must_use]
fn decoded<'a>(
    ids: impl Iterator<Item = u16>,
    raw: impl Fn(u16) -> Option<&'a [u8]>,
    capacity: u64,
) -> Option<BTreeMap<u16, Outline>> {
    let mut remaining = capacity;
    let mut ready = BTreeMap::<u16, Outline>::new();
    let mut visiting = BTreeSet::new();
    for id in ids {
        let mut tasks = vec![Task::Enter(id)];
        while let Some(task) = tasks.pop() {
            match task {
                Task::Enter(id) => {
                    if ready.contains_key(&id) {
                        continue;
                    }
                    remaining = remaining.checked_sub(1)?;
                    if !visiting.insert(id) {
                        return None;
                    }
                    let bytes = raw(id)?;
                    if bytes.is_empty() || (bytes.len() >= 10 && bytes.get(..2) == Some(&[0, 0])) {
                        ready.insert(id, Outline::from_points(Vec::new()));
                        visiting.remove(&id);
                        continue;
                    }
                    match Glyph::read(FontData::new(bytes)).ok()? {
                        Glyph::Simple(simple) => {
                            remaining =
                                remaining.checked_sub(u64::try_from(simple.num_points()).ok()?)?;
                            ready.insert(id, simple_outline(&simple, bytes)?);
                            visiting.remove(&id);
                        }
                        Glyph::Composite(composite) => {
                            let mut components = Vec::new();
                            for c in composite.components() {
                                remaining = remaining.checked_sub(1)?;
                                let transforms = [
                                    CompositeGlyphFlags::WE_HAVE_A_SCALE,
                                    CompositeGlyphFlags::WE_HAVE_AN_X_AND_Y_SCALE,
                                    CompositeGlyphFlags::WE_HAVE_A_TWO_BY_TWO,
                                ];
                                if transforms
                                    .into_iter()
                                    .filter(|flag| c.flags.contains(*flag))
                                    .count()
                                    > 1
                                {
                                    return None;
                                }
                                components.push(c);
                            }
                            if components
                                .last()?
                                .flags
                                .contains(CompositeGlyphFlags::MORE_COMPONENTS)
                            {
                                return None;
                            }
                            let children = components
                                .iter()
                                .rev()
                                .map(|c| c.glyph.to_u16())
                                .collect::<Vec<_>>();
                            tasks.push(Task::Finish(id, components));
                            tasks.extend(children.into_iter().map(Task::Enter));
                        }
                    }
                }
                Task::Finish(id, components) => {
                    let mut points = Vec::<Point>::new();
                    for c in components {
                        let child = ready.get(&c.glyph.to_u16())?;
                        remaining =
                            remaining.checked_sub(u64::try_from(child.points.len()).ok()?)?;
                        let offset = component_offset(&c, &points, &child.points)?;
                        for p in &child.points {
                            points.push(p.transformed(&c)?.translated(offset)?);
                        }
                    }
                    ready.insert(id, Outline::from_points(points));
                    visiting.remove(&id);
                }
            }
        }
    }
    Some(ready)
}

#[must_use]
fn simple_outline(simple: &SimpleGlyph<'_>, bytes: &[u8]) -> Option<Outline> {
    let ends = simple.end_pts_of_contours();
    let contours = usize::try_from(simple.number_of_contours()).ok()?;
    if ends.len() != contours
        || ends.windows(2).any(|pair| match pair {
            [a, b] => a.get() >= b.get(),
            _ => true,
        })
    {
        return None;
    }
    let prefix = 10_usize.checked_add(contours.checked_mul(2)?)?;
    let length = bytes.get(prefix..prefix.checked_add(2)?)?;
    let instructions = usize::from(u16::from_be_bytes(length.try_into().ok()?));
    bytes.get(..prefix.checked_add(2)?.checked_add(instructions)?)?;
    let count = simple.num_points();
    let mut points = vec![read_fonts::types::Point::<i32>::default(); count];
    let mut flags = vec![PointFlags::default(); count];
    simple.read_points_fast(&mut points, &mut flags).ok()?;
    let points = points
        .into_iter()
        .map(|p| Point::integers(i16::try_from(p.x).ok()?, i16::try_from(p.y).ok()?))
        .collect::<Option<Vec<_>>>()?;
    Some(Outline::from_points(points))
}

#[must_use]
fn component_offset(c: &Component, parent: &[Point], child: &[Point]) -> Option<Point> {
    match c.anchor {
        Anchor::Point { base, component } => {
            let base = parent.get(usize::from(base))?;
            let child = child.get(usize::from(component))?.transformed(c)?;
            Some(Point {
                x: base.x.subtract(child.x)?,
                y: base.y.subtract(child.y)?,
            })
        }
        Anchor::Offset { x, y } => {
            let offset = Point::integers(x, y)?;
            let scaled = c
                .flags
                .contains(CompositeGlyphFlags::SCALED_COMPONENT_OFFSET);
            let unscaled = c
                .flags
                .contains(CompositeGlyphFlags::UNSCALED_COMPONENT_OFFSET);
            match (scaled, unscaled) {
                (true, false) => offset.transformed(c),
                (false, true) => Some(offset),

                (false, false) => {
                    let transformed = offset.transformed(c)?;
                    Some(Point {
                        x: offset.x.union(transformed.x)?,
                        y: offset.y.union(transformed.y)?,
                    })
                }
                (true, true) => None,
            }
        }
    }
}
