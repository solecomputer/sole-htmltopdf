use super::{Edges, PageClass, UsableHeight};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ClassFrame {
    margin: Edges,
    usable_height: UsableHeight,
}

impl ClassFrame {
    #[must_use]
    pub(crate) const fn new(margin: Edges, usable_height: UsableHeight) -> Self {
        Self {
            margin,
            usable_height,
        }
    }

    #[must_use]
    pub(crate) const fn margin(self) -> Edges {
        self.margin
    }

    #[must_use]
    pub(crate) const fn usable_height(self) -> UsableHeight {
        self.usable_height
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ClassMargins {
    pub(crate) base: Edges,
    pub(crate) first: Edges,
    pub(crate) left: Edges,
    pub(crate) right: Edges,
}

impl ClassMargins {
    #[must_use]
    pub(crate) const fn uniform(margin: Edges) -> Self {
        Self {
            base: margin,
            first: margin,
            left: margin,
            right: margin,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ClassFrames {
    first: ClassFrame,
    left: ClassFrame,
    right: ClassFrame,
}

impl ClassFrames {
    #[must_use]
    pub(crate) const fn new(first: ClassFrame, left: ClassFrame, right: ClassFrame) -> Self {
        Self { first, left, right }
    }

    #[must_use]
    pub(crate) const fn of_class(self, class: PageClass) -> ClassFrame {
        match class {
            PageClass::First => self.first,
            PageClass::Left => self.left,
            PageClass::Right => self.right,
        }
    }

    #[must_use]
    pub(crate) fn of_index(self, index: usize) -> ClassFrame {
        self.of_class(PageClass::of_index(index))
    }

    #[must_use]
    pub(crate) fn shortest(self) -> UsableHeight {
        shorter(
            shorter(self.first.usable_height, self.left.usable_height),
            self.right.usable_height,
        )
    }

    #[must_use]
    pub(crate) fn tallest(self) -> UsableHeight {
        taller(
            taller(self.first.usable_height, self.left.usable_height),
            self.right.usable_height,
        )
    }

    #[must_use]
    pub(crate) fn shortest_class(self) -> PageClass {
        let mut best = (PageClass::First, self.first.usable_height);
        for (class, frame) in [(PageClass::Left, self.left), (PageClass::Right, self.right)] {
            if frame.usable_height.get() < best.1.get() {
                best = (class, frame.usable_height);
            }
        }
        best.0
    }
}

fn shorter(a: UsableHeight, b: UsableHeight) -> UsableHeight {
    if b.get() < a.get() { b } else { a }
}

fn taller(a: UsableHeight, b: UsableHeight) -> UsableHeight {
    if b.get() > a.get() { b } else { a }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ShortestLimits {
    pub(crate) rows: usize,
    pub(crate) pictures: usize,
}

pub(crate) const HORIZONTAL_TOTAL_TOLERANCE: f32 = 0.0005;

#[must_use]
pub(crate) fn horizontal_total(margin: Edges) -> f32 {
    margin.left.get() + margin.right.get()
}

#[must_use]
pub(crate) fn matches_total(total: f32, base: f32) -> bool {
    (total - base).abs() <= HORIZONTAL_TOTAL_TOLERANCE
}
