use super::inline::{BoxStyle, Run, tokenize};
use crate::contracts::{BoxFlexBasis, BoxNode, BoxSizing, Display, Error, FlexDirection, Width};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Intrinsic {
    pub(super) min: f32,

    pub(super) max: f32,
}

impl Intrinsic {
    #[must_use]
    pub(super) fn of(node: &BoxNode) -> Self {
        Self::bare_content(node)
            .with_declared_width(node)
            .plus_padding(node)
    }

    #[must_use]
    pub(super) fn content_of(node: &BoxNode) -> Self {
        Self::bare_content(node).plus_padding(node)
    }

    #[must_use]
    fn bare_content(node: &BoxNode) -> Self {
        if matches!(node.display, Display::Flex | Display::InlineFlex) && is_row(node) {
            return Self::of_flex_row(node);
        }
        let mut widest = Self { min: 0.0, max: 0.0 };
        let mut inline = Candidate::new();
        Self::walk(node, &mut inline, &mut widest);

        widest.absorb(inline.measure());
        widest
    }

    #[must_use]
    fn of_flex_row(node: &BoxNode) -> Self {
        let mut inline = Candidate::new();
        let mut own = Self { min: 0.0, max: 0.0 };
        Self::own_content(node, &mut inline, &mut own);
        own.absorb(inline.measure());

        let gap = node.flex_container.column_gap.resolve(0.0);
        let mut row = Self { min: 0.0, max: 0.0 };

        if let crate::contracts::FlexWrap::Grid(count) = node.flex_container.wrap {
            let (limit, preferred) = match count {
                crate::contracts::GridTracks::Fixed(n) => (n.get(), 0.0),
                crate::contracts::GridTracks::Fit(minimum)
                | crate::contracts::GridTracks::Fill(minimum) => (1, minimum.get()),
            };
            let mut occupied = 0_u16;
            for card in node.children.iter().filter(|child| is_flex_item(child)) {
                occupied = occupied.saturating_add(1).min(limit);
                row.absorb(Self::content_of(card).plus_margins(card));
            }

            let gutters = gap * f32::from(occupied.saturating_sub(1));

            if occupied > 0 || matches!(count, crate::contracts::GridTracks::Fill(_)) {
                row.max = (row.max * f32::from(occupied) + gutters).max(preferred);
            }
            row.absorb(own);
            return row;
        }
        let items = node
            .children
            .iter()
            .filter(|child| is_flex_item(child))
            .map(Self::of_flex_item);
        for (index, item) in items.enumerate() {
            if index > 0 {
                row.min += gap;
                row.max += gap;
            }
            row.min += item.min;
            row.max += item.max;
        }
        row.absorb(own);
        row
    }

    #[must_use]
    fn of_flex_item(child: &BoxNode) -> Self {
        let horizontal = child.margin.left.get() + child.margin.right.get();
        let content = Self::content_of(child);
        let max = fixed_outer(child).map_or(content.max, |outer| outer.max(content.min));
        Self {
            min: content.min + horizontal,
            max: max + horizontal,
        }
    }

    fn own_content(node: &BoxNode, inline: &mut Candidate, widest: &mut Self) {
        let style = BoxStyle {
            lines: crate::contracts::LineLimits::default(),

            marks: node.marks.clone(),
            white_space: node.white_space,
            tab_size: node.tab_size,
            word_wrap: node.word_wrap,

            link: node.link.clone(),
            face: node.face,

            authored_face: node.authored_face.clone(),
            font_size: node.font_size,
            line_height: node.line_height,
            text_indent: 0.0,
            text_align: node.text_align,
            text_align_last: node.text_align_last,
            colour: node.colour,
            surface: node.surface,

            band: crate::contracts::Band::Canvas,
        };

        match &node.content {
            crate::contracts::InlineContent::Text(text) => {
                let mut pieces = Vec::new();

                super::inline::push_text(&style, text.clone(), &mut pieces);
                for piece in pieces {
                    match piece {
                        super::inline::InlinePiece::Run(run) => inline.push_run(run),
                        super::inline::InlinePiece::Break => {
                            widest.absorb(inline.measure());
                            inline.clear();
                        }

                        super::inline::InlinePiece::Flex(_)
                        | super::inline::InlinePiece::InlineBlock(_)
                        | super::inline::InlinePiece::Image(_)
                        | super::inline::InlinePiece::Mark(_) => {}
                    }
                }
            }

            crate::contracts::InlineContent::Placed(image) => {
                let picture = super::inline::Picture::new(
                    *image,
                    None,
                    node.width,
                    node.max_width,
                    node.picture_style,
                    node.font_size,
                );
                inline.push_run(super::inline::run_of(&style, picture));
            }

            crate::contracts::InlineContent::Vector(graphic) => {
                let picture = super::inline::Picture::vector(
                    std::sync::Arc::clone(graphic),
                    None,
                    node.width,
                    node.max_width,
                    node.picture_style,
                    node.font_size,
                );
                inline.push_run(super::inline::run_of(&style, picture));
            }

            #[allow(
                clippy::match_same_arms,
                reason = "an unresolved request and an empty box contribute nothing for \
                          different reasons; merging couples two unrelated rules"
            )]
            crate::contracts::InlineContent::Replaced(_) => {}
            crate::contracts::InlineContent::Empty
            | crate::contracts::InlineContent::ForcedBreak => {}
        }
    }

    fn walk(node: &BoxNode, inline: &mut Candidate, widest: &mut Self) {
        Self::own_content(node, inline, widest);
        for child in &node.children {
            if child.content == crate::contracts::InlineContent::ForcedBreak {
                widest.absorb(inline.measure());
                inline.clear();
                continue;
            }
            match child.display {
                Display::Inline => Self::walk(child, inline, widest),

                Display::Column | Display::ColumnGroup => {}

                Display::Flex if is_row(child) => {
                    widest.absorb(inline.measure());
                    inline.clear();
                    let own = Self::bare_content(child)
                        .with_declared_width(child)
                        .plus_padding(child)
                        .plus_margins(child);
                    widest.absorb(own);
                }

                Display::InlineFlex | Display::InlineBlock => {
                    let atom = Self::bare_content(child)
                        .with_declared_width(child)
                        .plus_padding(child)
                        .plus_margins(child);
                    inline.add_atom(atom);
                }
                Display::Block
                | Display::Flex
                | Display::Table
                | Display::RowGroup
                | Display::Row
                | Display::Cell => {
                    widest.absorb(inline.measure());
                    inline.clear();
                    let mut nested = Candidate::new();
                    let mut inner = Self { min: 0.0, max: 0.0 };
                    Self::walk(child, &mut nested, &mut inner);
                    inner.absorb(nested.measure());
                    widest.absorb(
                        inner
                            .with_declared_width(child)
                            .plus_padding(child)
                            .plus_margins(child),
                    );
                }
            }
        }
    }

    pub(super) fn absorb(&mut self, other: Self) {
        self.min = self.min.max(other.min);
        self.max = self.max.max(other.max);
    }

    #[must_use]
    pub(super) fn of_runs(runs: &[Run]) -> Self {
        let mut min = 0.0_f32;
        let mut max = 0.0_f32;

        let mut unbroken = 0.0_f32;
        let tokens = tokenize(runs);
        for token in &tokens {
            let word = token.word_advance;

            let narrowest = runs
                .get(token.run)
                .and_then(|run| run.picture.as_ref())
                .map_or(word, super::inline::Picture::minimum_width);
            let space = if token.space_before {
                token.space_advance
            } else {
                0.0
            };
            unbroken = if token.keep {
                unbroken + space + narrowest
            } else {
                narrowest
            };

            min = min.max(
                token
                    .anywhere_minimum(runs)
                    .unwrap_or(unbroken - token.hang),
            );

            if token.space_before && max > 0.0 {
                max += token.space_advance;
            }
            max += word;
        }

        max -= super::inline::hanging(tokens.iter().rev());
        Self { min, max }
    }

    #[must_use]
    pub(super) fn plus_margins(self, node: &BoxNode) -> Self {
        let outside = node.margin.left.get() + node.margin.right.get();
        Self {
            min: self.min + outside,
            max: self.max + outside,
        }
    }

    #[must_use]
    pub(super) fn plus_padding(self, node: &BoxNode) -> Self {
        let extra = node.padding.left.get() + node.padding.right.get() + node.border.horizontal();
        Self {
            min: self.min + extra,
            max: self.max + extra,
        }
    }

    #[must_use]
    pub(super) fn with_declared_width(self, node: &BoxNode) -> Self {
        let crate::contracts::Width::Fixed(spacing) = node.width else {
            return self;
        };
        let Ok(declared) = spacing.resolve(node.font_size) else {
            return self;
        };
        let content = match node.box_sizing {
            crate::contracts::BoxSizing::ContentBox => declared.get(),
            crate::contracts::BoxSizing::BorderBox => (declared.get()
                - node.padding.left.get()
                - node.padding.right.get()
                - node.border.horizontal())
            .max(0.0),
        };
        Self {
            min: self.min.max(content),
            max: self.max.max(content),
        }
    }
}

fn is_row(node: &BoxNode) -> bool {
    matches!(node.flex_container.direction, FlexDirection::Row)
}

#[must_use]
pub(super) fn is_flex_item(child: &BoxNode) -> bool {
    !matches!(&child.content, crate::contracts::InlineContent::Text(text) if is_collapsible_only(text))
        || !child.children.is_empty()
}

#[must_use]
fn is_collapsible_only(text: &str) -> bool {
    text.chars()
        .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{000C}'))
}

#[must_use]
fn fixed_outer(child: &BoxNode) -> Option<f32> {
    if !matches!(child.flex_item.basis, BoxFlexBasis::Auto) {
        return None;
    }
    let Width::Fixed(spacing) = child.width else {
        return None;
    };
    let declared = spacing.resolve(child.font_size).ok()?.get();
    let inset = child.padding.left.get() + child.padding.right.get() + child.border.horizontal();
    Some(match child.box_sizing {
        BoxSizing::ContentBox => declared + inset,
        BoxSizing::BorderBox => declared.max(inset),
    })
}

pub(super) fn inline_block_width(node: &BoxNode, available: f32) -> Result<f32, Error> {
    let margins = node.margin.left.get() + node.margin.right.get();
    let declared = match node.width {
        Width::Auto => None,
        Width::Fixed(value) => Some(value.resolve(node.font_size)?.get()),
        Width::Percent(fraction) => Some(available * fraction),
    };
    let width = if let Some(declared) = declared {
        match node.box_sizing {
            BoxSizing::BorderBox => declared + margins,
            BoxSizing::ContentBox => {
                let outside =
                    node.padding.left.get() + node.padding.right.get() + node.border.horizontal();
                declared + margins + outside
            }
        }
    } else {
        let content = Intrinsic::content_of(node);
        content
            .max
            .min(content.min.max(available - margins))
            .max(0.0)
            + margins
    };
    Ok(width.min(available).max(0.0))
}

struct Candidate {
    runs: Vec<Run>,

    atoms_min: f32,

    atoms_max: f32,
}

impl Candidate {
    fn new() -> Self {
        Self {
            runs: Vec::new(),
            atoms_min: 0.0,
            atoms_max: 0.0,
        }
    }

    fn push_run(&mut self, run: Run) {
        self.runs.push(run);
    }

    fn add_atom(&mut self, atom: Intrinsic) {
        self.atoms_min = self.atoms_min.max(atom.min);
        self.atoms_max += atom.max;
    }

    fn clear(&mut self) {
        self.runs.clear();
        self.atoms_min = 0.0;
        self.atoms_max = 0.0;
    }

    fn measure(&self) -> Intrinsic {
        let text = Intrinsic::of_runs(&self.runs);
        Intrinsic {
            min: text.min.max(self.atoms_min),
            max: text.max + self.atoms_max,
        }
    }
}
