use super::{AuthorPage, Furniture, PageEdge};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageContext {
    First,
    Left,
    Right,
}

impl PageContext {
    #[must_use]
    pub(crate) const fn selector(self) -> &'static str {
        match self {
            Self::First => ":first",
            Self::Left => ":left",
            Self::Right => ":right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageClass {
    First,

    Left,

    Right,
}

impl PageClass {
    #[must_use]
    pub(crate) fn of_index(index: usize) -> Self {
        if index == 0 {
            Self::First
        } else if index % 2 == 1 {
            Self::Left
        } else {
            Self::Right
        }
    }

    #[must_use]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::First => "the first page",
            Self::Left => "left pages",
            Self::Right => "right pages",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Progression {
    #[default]
    LeftToRight,
    RightToLeft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageSide {
    Left,
    Right,
    Recto,
    Verso,
}

impl PageSide {
    #[must_use]
    pub(crate) fn lands_on(self, index: usize, progression: Progression) -> Option<bool> {
        match progression {
            Progression::RightToLeft => None,
            Progression::LeftToRight => {
                let on_right = index.is_multiple_of(2);
                let wants_right = matches!(self, Self::Right | Self::Recto);
                Some(on_right == wants_right)
            }
        }
    }
}

fn applicable(class: PageClass, progression: Progression) -> &'static [PageContext] {
    match (class, progression) {
        (PageClass::First, Progression::LeftToRight) => &[PageContext::Right, PageContext::First],
        (PageClass::First, Progression::RightToLeft) => &[PageContext::First],
        (PageClass::Left, Progression::LeftToRight) => &[PageContext::Left],
        (PageClass::Right, Progression::LeftToRight) => &[PageContext::Right],
        (PageClass::Left | PageClass::Right, Progression::RightToLeft) => &[],
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ContextRule {
    pub(crate) context: PageContext,
    pub(crate) furniture: Furniture,

    pub(crate) margins: AuthorPage,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PageFurniture {
    unqualified: Furniture,
    contexts: Vec<ContextRule>,
    progression: Progression,
}

impl PageFurniture {
    pub(crate) fn add_sheet(&mut self, unqualified: Furniture, contexts: Vec<ContextRule>) {
        crate::css::merge_furniture(&mut self.unqualified, unqualified);
        self.contexts.extend(contexts);
    }

    pub(crate) fn absorb(&mut self, other: Self) {
        crate::css::merge_furniture(&mut self.unqualified, other.unqualified);
        self.contexts.extend(other.contexts);
    }

    pub(crate) fn set_progression(&mut self, progression: Progression) {
        self.progression = progression;
    }

    #[must_use]
    pub(crate) fn progression(&self) -> Progression {
        self.progression
    }

    pub(crate) fn has_side_context(&self) -> bool {
        self.contexts
            .iter()
            .any(|rule| matches!(rule.context, PageContext::Left | PageContext::Right))
    }

    #[must_use]
    pub(crate) fn for_class(&self, class: PageClass) -> Furniture {
        let mut out = self.unqualified.clone();
        for context in applicable(class, self.progression) {
            for rule in self.contexts.iter().filter(|rule| rule.context == *context) {
                crate::css::merge_furniture(&mut out, rule.furniture.clone());
            }
        }
        out
    }

    #[must_use]
    pub(crate) fn unqualified(&self) -> &Furniture {
        &self.unqualified
    }

    #[must_use]
    pub(crate) fn class_geometry(&self, class: PageClass, base: AuthorPage) -> AuthorPage {
        let mut out = base;
        for context in applicable(class, self.progression) {
            for rule in self.contexts.iter().filter(|rule| rule.context == *context) {
                out.merge(rule.margins);
            }
        }
        out
    }

    #[must_use]
    pub(crate) fn side_margins_declared(&self) -> Vec<(PageContext, PageEdge)> {
        let mut out = Vec::new();
        for rule in self
            .contexts
            .iter()
            .filter(|rule| matches!(rule.context, PageContext::Left | PageContext::Right))
        {
            for edge in [
                PageEdge::Top,
                PageEdge::Bottom,
                PageEdge::Left,
                PageEdge::Right,
            ] {
                if rule.margins.margin(edge).is_some() {
                    out.push((rule.context, edge));
                }
            }
        }
        out
    }

    #[must_use]
    pub(crate) fn context_declares(&self, class: PageClass, edge: PageEdge) -> bool {
        applicable(class, self.progression).iter().any(|context| {
            self.contexts
                .iter()
                .any(|rule| rule.context == *context && rule.margins.margin(edge).is_some())
        })
    }
}
