use super::contracts::push_link_region;
use super::pictures::{DrawnPicture, Picture, emit_alone, run_of};
use super::tokens::{tokenize, tokenize_placed, words};
use crate::contracts::{
    Band, BoxNode, Error, FlowFragment, FlowUnit, InlineContent, Length, TextAlign,
};
use crate::layout::blocks::Collapse;

use super::atoms::{LaidAtom, lay_atom};
use super::contracts::{BoxStyle, InlinePiece, LineContext, Piece, Run, Token, assemble};

const WORD_ROUNDOFF: f32 = 0.01;

impl Run {
    pub(super) fn picture_lift(&self, height: f32) -> f32 {
        let centred = self.marks.middle.map_or(0.0, |above| above - height / 2.0);
        self.marks.raise + centred
    }

    pub(super) fn ink_extent(&self) -> (f32, f32) {
        let (above, below) = self.authored_face.as_ref().map_or_else(
            || self.face.ink_extent(self.font_size.get()),
            |face| face.ink_extent(self.font_size.get()),
        );
        (above + self.marks.raise, below - self.marks.raise)
    }
}

impl Run {
    #[must_use]
    pub(crate) fn of(style: &BoxStyle, text: String) -> Self {
        Self {
            link: style.link.clone(),
            text,
            face: style.face,

            authored_face: style.authored_face.clone(),
            font_size: style.font_size,
            line_height: style.line_height,
            colour: style.colour,

            marks: style.marks.clone(),
            picture: None,
            anchors: Vec::new(),
            anchors_after: Vec::new(),
            white_space: style.white_space,
            word_wrap: style.word_wrap,
        }
    }

    #[must_use]
    pub(crate) fn width_of(&self, text: &str) -> f32 {
        self.position(text).0
    }

    pub(super) fn position(&self, text: &str) -> (f32, Option<crate::font::PositionedRun>) {
        let tracking = self.marks.tracking;
        let unshaped = || {
            crate::reader_text::measure(self.face, text, self.font_size.get())
                + tracking.extra(text)
        };
        let (width, positioned) = self.authored_face.as_ref().map_or_else(
            || (unshaped(), None),
            |face| {
                let positioned = face
                    .shape(text, self.font_size.get())
                    .map(|run| tracking.applied_to(run));
                (
                    positioned.as_ref().map_or_else(unshaped, |run| run.advance),
                    positioned,
                )
            },
        );
        (width.max(0.0), positioned)
    }
}

pub(crate) fn gather(node: BoxNode, out: &mut Vec<InlinePiece>, flattened: &mut bool) {
    if node.display == crate::contracts::Display::InlineFlex {
        out.push(InlinePiece::Flex(Box::new(node)));
        return;
    }
    if node.display == crate::contracts::Display::InlineBlock {
        out.push(InlinePiece::InlineBlock(Box::new(node)));
        return;
    }

    if node.display != crate::contracts::Display::Inline {
        *flattened = true;
    }

    if let Some(anchor) = node.anchor {
        out.push(InlinePiece::Mark(anchor));
    }
    let style = BoxStyle {
        lines: crate::contracts::LineLimits::default(),

        marks: node.marks.clone(),
        white_space: node.white_space,
        tab_size: node.tab_size,
        word_wrap: node.word_wrap,
        link: node.link,
        face: node.face,
        authored_face: node.authored_face,
        font_size: node.font_size,
        line_height: node.line_height,
        text_indent: 0.0,
        text_align: node.text_align,
        text_align_last: node.text_align_last,
        colour: node.colour,

        surface: node.surface,

        band: crate::contracts::Band::Canvas,
    };
    let (width, max_width, picture_style) = (node.width, node.max_width, node.picture_style);
    let BoxNode {
        content, children, ..
    } = node;

    #[allow(
        clippy::match_same_arms,
        reason = "distinct cases whose bodies coincide; merging couples them"
    )]
    match content {
        InlineContent::Text(text) => super::white_space::push_text(&style, text, out),

        InlineContent::ForcedBreak => out.push(InlinePiece::Break),

        InlineContent::Replaced(_) => {}

        InlineContent::Placed(image) => out.push(InlinePiece::Image(
            Picture::new(
                image,
                style.link,
                width,
                max_width,
                picture_style,
                style.font_size,
            )
            .lifted(style.marks.raise, style.marks.middle)
            .seen(&style.marks),
        )),

        InlineContent::Vector(graphic) => out.push(InlinePiece::Image(
            Picture::vector(
                graphic,
                style.link,
                width,
                max_width,
                picture_style,
                style.font_size,
            )
            .lifted(style.marks.raise, style.marks.middle)
            .seen(&style.marks),
        )),
        InlineContent::Empty => {}
    }
    for child in children {
        gather(child, out, flattened);
    }
}

fn emit_blank_line(
    block: &BoxStyle,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut crate::layout::contracts::Sink<'_>,
) -> Result<(), Error> {
    pending.flush_into(cursor);
    let height = block.line_height.get();
    let unit = FlowUnit::line(
        Length::try_new(*cursor, "a blank line's top")?,
        Length::try_new(height, "a blank line's height")?,
        block.band,
        Vec::new(),
    )?;
    sink.units.push(unit)?;
    *cursor += height;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
#[must_use = "formatting errors must be propagated"]
pub(crate) fn emit_pieces(
    pieces: &mut Vec<InlinePiece>,
    block: &BoxStyle,
    indent: &mut f32,
    left: f32,
    available: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut crate::layout::contracts::Sink<'_>,
) -> Result<(), Error> {
    let first = sink.units.len();
    if pieces
        .iter()
        .any(|piece| matches!(piece, InlinePiece::Flex(_) | InlinePiece::InlineBlock(_)))
    {
        emit_mixed_pieces(pieces, block, left, available, cursor, pending, sink)?;
        sink.keep_lines(first, block.lines);
        return Ok(());
    }
    let gathered = std::mem::take(pieces);
    let alone = super::pictures::alone_on_their_lines(&gathered);
    let mut runs: Vec<Run> = Vec::new();

    let mut line_ended = false;

    let mut carried: Vec<crate::fragments::AnchorId> = Vec::new();
    for (piece, alone) in gathered.into_iter().zip(alone) {
        match piece {
            InlinePiece::Run(mut run) => {
                run.anchors.append(&mut carried);
                runs.push(run);
            }
            InlinePiece::Mark(anchor) => carried.push(anchor),

            InlinePiece::Flex(_) | InlinePiece::InlineBlock(_) => {}

            InlinePiece::Image(picture) if alone => {
                emit_lines(
                    &mut runs, block, left, available, indent, cursor, pending, sink,
                )?;

                pend_marks(sink, std::mem::take(&mut carried), left)?;
                let shift = std::mem::take(indent).clamp(0.0, available.max(0.0));
                emit_alone(
                    picture,
                    block,
                    left + shift,
                    available - shift,
                    cursor,
                    pending,
                    sink,
                )?;
                line_ended = true;
            }

            InlinePiece::Image(picture) => {
                let mut picture_run = run_of(block, picture);
                picture_run.anchors.append(&mut carried);
                runs.push(picture_run);
            }
            InlinePiece::Break => {
                if tokenize(&runs).is_empty() {
                    let mut marks = take_run_marks(&mut runs);
                    marks.append(&mut carried);
                    pend_marks(sink, marks, left)?;
                    if !line_ended {
                        emit_blank_line(block, cursor, pending, sink)?;
                        *indent = 0.0;
                    }
                } else {
                    if let Some(last) = runs.last_mut() {
                        last.anchors_after.append(&mut carried);
                    }
                    emit_lines(
                        &mut runs, block, left, available, indent, cursor, pending, sink,
                    )?;
                }
                line_ended = false;
            }
        }
    }

    if !carried.is_empty() {
        if let Some(last) = runs.last_mut() {
            last.anchors_after.append(&mut carried);
        } else {
            let at = crate::contracts::Length::try_new(left, "a fragment mark's left edge")?;
            for anchor in carried {
                sink.units.mark_next(anchor, at);
            }
        }
    }
    emit_lines(
        &mut runs, block, left, available, indent, cursor, pending, sink,
    )?;
    sink.keep_lines(first, block.lines);
    Ok(())
}

fn pend_marks(
    sink: &mut crate::layout::contracts::Sink<'_>,
    marks: Vec<crate::fragments::AnchorId>,
    left: f32,
) -> Result<(), Error> {
    if marks.is_empty() {
        return Ok(());
    }
    let at = crate::contracts::Length::try_new(left, "a fragment mark's left edge")?;
    for anchor in marks {
        sink.units.mark_next(anchor, at);
    }
    Ok(())
}

fn take_run_marks(runs: &mut Vec<Run>) -> Vec<crate::fragments::AnchorId> {
    let mut marks = Vec::new();
    for run in runs.iter_mut() {
        marks.append(&mut run.anchors);
        marks.append(&mut run.anchors_after);
    }
    runs.clear();
    marks
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WordBoundary {
    Joined,
    Spaced,
    FreshLine,
    Continuation,
}

enum MixedItem {
    Word {
        run: usize,
        word: String,
        boundary: WordBoundary,
    },
    Atom {
        node: Box<BoxNode>,
        width: f32,
        space_before: bool,
        space_width: f32,
    },
}

impl MixedItem {
    fn width(&self, runs: &[Run], first: bool) -> f32 {
        match self {
            Self::Word {
                run,
                word,
                boundary,
            } => runs.get(*run).map_or(0.0, |style| {
                let mut text = String::new();
                if !first && *boundary == WordBoundary::Spaced {
                    text.push(' ');
                }
                text.push_str(word);
                style.width_of(&text)
            }),
            Self::Atom {
                width,
                space_before,
                space_width,
                ..
            } => {
                width
                    + if !first && *space_before {
                        *space_width
                    } else {
                        0.0
                    }
            }
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the mixed inline producer receives the same flow context as the ordinary inline producer it replaces and owns one exhaustive source-order dispatch"
)]
fn emit_mixed_pieces(
    pieces: &mut Vec<InlinePiece>,
    block: &BoxStyle,
    left: f32,
    available: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut crate::layout::contracts::Sink<'_>,
) -> Result<(), Error> {
    let mut runs = Vec::new();
    let mut line = Vec::new();
    let mut line_width = 0.0_f32;
    let mut whitespace_pending = false;
    for piece in std::mem::take(pieces) {
        match piece {
            InlinePiece::Mark(_) => {}
            InlinePiece::Run(run) => {
                let run_index = runs.len();

                let text = run.text.clone();
                runs.push(run);

                let style = runs.last();
                debug_assert!(style.is_some());
                whitespace_pending |= text.starts_with(|c: char| c.is_ascii_whitespace());
                for (position, part, word) in words(&text) {
                    let space = part == 0 && (whitespace_pending || position > 0);

                    let split = style.is_some_and(|run| {
                        run.needs_split(LineContext::Mixed, available + WORD_ROUNDOFF, || {
                            run.width_of(word)
                        })
                    });
                    let mut emit = |piece: &str, first: bool| {
                        let item = MixedItem::Word {
                            run: run_index,
                            word: piece.to_owned(),
                            boundary: if !first {
                                WordBoundary::Continuation
                            } else if !space {
                                WordBoundary::Joined
                            } else if split {
                                WordBoundary::FreshLine
                            } else {
                                WordBoundary::Spaced
                            },
                        };
                        push_mixed(
                            item,
                            &mut line,
                            &mut line_width,
                            &runs,
                            block,
                            left,
                            available,
                            cursor,
                            pending,
                            sink,
                        )
                    };
                    if split {
                        for (offset, cluster) in super::tokens::clusters(word).enumerate() {
                            emit(cluster, offset == 0)?;
                        }
                    } else {
                        emit(word, true)?;
                    }
                    whitespace_pending = false;
                }
                whitespace_pending |= text.ends_with(|c: char| c.is_ascii_whitespace());
            }
            InlinePiece::Flex(node) => {
                let width = crate::layout::flex::inline_width(&node, available)?;
                let item = atom_item(node, width, whitespace_pending, &runs);
                push_mixed(
                    item,
                    &mut line,
                    &mut line_width,
                    &runs,
                    block,
                    left,
                    available,
                    cursor,
                    pending,
                    sink,
                )?;
                whitespace_pending = false;
            }
            InlinePiece::InlineBlock(node) => {
                let width = crate::layout::intrinsic_width::inline_block_width(&node, available)?;
                let item = atom_item(node, width, whitespace_pending, &runs);
                push_mixed(
                    item,
                    &mut line,
                    &mut line_width,
                    &runs,
                    block,
                    left,
                    available,
                    cursor,
                    pending,
                    sink,
                )?;
                whitespace_pending = false;
            }
            InlinePiece::Break => {
                if line.is_empty() {
                    emit_blank_line(block, cursor, pending, sink)?;
                } else {
                    place_mixed_line(
                        std::mem::take(&mut line),
                        line_width,
                        &runs,
                        block,
                        left,
                        available,
                        cursor,
                        pending,
                        sink,
                    )?;
                    line_width = 0.0;
                }
                whitespace_pending = false;
            }
            InlinePiece::Image(picture) => {
                if !line.is_empty() {
                    place_mixed_line(
                        std::mem::take(&mut line),
                        line_width,
                        &runs,
                        block,
                        left,
                        available,
                        cursor,
                        pending,
                        sink,
                    )?;
                    line_width = 0.0;
                }
                emit_alone(picture, block, left, available, cursor, pending, sink)?;
                whitespace_pending = false;
            }
        }
    }
    if !line.is_empty() {
        place_mixed_line(
            line, line_width, &runs, block, left, available, cursor, pending, sink,
        )?;
    }
    Ok(())
}

fn atom_item(node: Box<BoxNode>, width: f32, space_before: bool, runs: &[Run]) -> MixedItem {
    MixedItem::Atom {
        node,
        width,
        space_before,
        space_width: runs.last().map_or(0.0, |run| run.width_of(" ")),
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "line breaking needs the candidate, current line, immutable styles and the ordinary flow context"
)]
fn push_mixed(
    item: MixedItem,
    line: &mut Vec<MixedItem>,
    line_width: &mut f32,
    runs: &[Run],
    block: &BoxStyle,
    left: f32,
    available: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut crate::layout::contracts::Sink<'_>,
) -> Result<(), Error> {
    let addition = item.width(runs, line.is_empty());
    let fresh = matches!(
        item,
        MixedItem::Word {
            boundary: WordBoundary::FreshLine,
            ..
        }
    );
    let slack = if matches!(
        item,
        MixedItem::Word {
            boundary: WordBoundary::Continuation,
            ..
        }
    ) {
        WORD_ROUNDOFF
    } else {
        0.0
    };
    if !line.is_empty() && (fresh || *line_width + addition > available + slack) {
        place_mixed_line(
            std::mem::take(line),
            *line_width,
            runs,
            block,
            left,
            available,
            cursor,
            pending,
            sink,
        )?;
        *line_width = 0.0;
    }
    *line_width += item.width(runs, line.is_empty());
    line.push(item);
    Ok(())
}

enum ReadyMixed {
    Word {
        run: usize,
        text: String,
        x: f32,
        continuation: bool,
    },
    Atom(LaidAtom),
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "a line owns its source items, styles, containing geometry, cursor and output lanes; preparation and consumption stay paired at this loss-sensitive seam"
)]
fn place_mixed_line(
    line: Vec<MixedItem>,
    line_width: f32,
    runs: &[Run],
    block: &BoxStyle,
    left: f32,
    available: f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut crate::layout::contracts::Sink<'_>,
) -> Result<(), Error> {
    pending.flush_into(cursor);
    let alignment = match block.text_align {
        TextAlign::Left | TextAlign::Justify => 0.0,
        TextAlign::Right => available - line_width,
        TextAlign::Center => (available - line_width) / 2.0,
    };
    record_if_line_overruns(sink, left + alignment, line_width);

    let mut x = left + alignment;
    let mut ready = Vec::with_capacity(line.len());
    let mut text_height = 0.0_f32;
    for (position, item) in line.into_iter().enumerate() {
        match item {
            MixedItem::Word {
                run,
                word,
                boundary,
            } => {
                let Some(style) = runs.get(run) else {
                    continue;
                };
                let mut text = String::new();
                if position > 0 && boundary == WordBoundary::Spaced {
                    text.push(' ');
                }
                text.push_str(&word);
                let width = style.width_of(&text);
                text_height = text_height.max(style.line_height.get());
                ready.push(ReadyMixed::Word {
                    run,
                    text,
                    x,
                    continuation: boundary == WordBoundary::Continuation,
                });
                x += width;
            }
            MixedItem::Atom {
                node,
                width,
                space_before,
                space_width,
            } => {
                if position > 0 && space_before {
                    x += space_width;
                }
                ready.push(ReadyMixed::Atom(lay_atom(*node, x, width, sink)?));
                x += width;
            }
        }
    }
    let text_baseline = ready
        .iter()
        .filter_map(|item| match item {
            ReadyMixed::Word { run, .. } => runs.get(*run),
            ReadyMixed::Atom(_) => None,
        })
        .map(|run| {
            run.authored_face.as_ref().map_or_else(
                || run.face.baseline_offset(run.font_size.get(), text_height),
                |face| face.baseline_offset(run.font_size.get(), text_height),
            )
        })
        .fold(0.0_f32, f32::max);
    let line_baseline = ready
        .iter()
        .fold(text_baseline, |baseline, item| match item {
            ReadyMixed::Word { .. } => baseline,
            ReadyMixed::Atom(atom) => baseline.max(atom.baseline),
        });
    let below_baseline = ready.iter().fold(
        (text_height - text_baseline).max(0.0),
        |below, item| match item {
            ReadyMixed::Word { .. } => below,
            ReadyMixed::Atom(atom) => below.max((atom.height - atom.baseline).max(0.0)),
        },
    );
    let line_height = line_baseline + below_baseline;
    let text_offset = line_baseline - text_baseline;
    let mut flows = Vec::with_capacity(ready.len());
    let mut decorations = Vec::new();
    let mut fragments = Vec::new();
    let mut links = Vec::new();
    let mut ready = ready.into_iter().peekable();
    while let Some(item) = ready.next() {
        match item {
            ReadyMixed::Word { run, text, x, .. } => {
                let Some(style) = runs.get(run) else {
                    continue;
                };
                let (width, positioned) = style.position(&text);
                let fragment = FlowFragment {
                    text,
                    x: Length::try_new(x, "placing text beside an inline flex atom")?,
                    y: Length::try_new(
                        text_baseline - style.marks.raise,
                        "placing an atomic inline baseline",
                    )?,
                    line_height: Length::try_new(text_height, "placing an atomic inline line")?,
                    font_size: style.font_size,
                    face: style.face,
                    positioned,
                    colour: style.colour,
                    rules: style.marks.rules(width, None),
                    painted: style.marks.paints(),
                    tracking: style.marks.tracking,
                };
                push_link_region(
                    &mut links,
                    style,
                    fragment.positioned.as_ref(),
                    x,
                    text_baseline,
                    width,
                )?;
                fragments.push(fragment);

                if matches!(ready.peek(), Some(ReadyMixed::Word { run: next, continuation: true, .. }) if *next == run)
                {
                    continue;
                }
                let unit = FlowUnit::line_with_links(
                    Length::try_new(0.0, "an atomic inline text top")?,
                    Length::try_new(text_height, "an atomic inline text height")?,
                    Band::Canvas,
                    std::mem::take(&mut fragments),
                    std::mem::take(&mut links),
                )?;
                flows.push(crate::contracts::FlexItemFlow::new(vec![unit], text_offset));
            }
            ReadyMixed::Atom(mut atom) => {
                let offset = line_baseline - atom.baseline;
                flows.push(crate::contracts::FlexItemFlow::new(atom.units, offset));
                decorations.extend(atom.decorations.drain(..).map(|item| (item, offset)));
            }
        }
    }
    let top = *cursor;
    sink.units.push(FlowUnit::inline_line(
        Length::try_new(top, "the top of a line with an inline flex atom")?,
        Length::try_new(line_height, "the height of a line with an inline flex atom")?,
        Length::try_new(
            top + line_baseline,
            "the baseline of a line with an inline flex atom",
        )?,
        block.band,
        flows,
    )?)?;
    let member = [sink.units.len().saturating_sub(1)];
    for (decoration, offset) in decorations {
        match decoration.rebased(top + offset, &member, sink.units) {
            Ok(rebased) => sink.decorations.push(rebased),
            Err(Error::DecorationExtentDisagreesWithMembers { .. }) => {
                *sink.not_enclosing = sink.not_enclosing.saturating_add(1);
            }
            Err(other) => return Err(other),
        }
    }
    *cursor += line_height;
    Ok(())
}

#[allow(
    clippy::too_many_arguments,
    reason = "the same geometry-and-sink parameters as its sibling emitters, which allow it alike"
)]
fn emit_lines(
    runs: &mut Vec<Run>,
    block: &BoxStyle,
    left: f32,
    available: f32,
    indent: &mut f32,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut crate::layout::contracts::Sink<'_>,
) -> Result<(), Error> {
    let mut gathered = std::mem::take(runs);

    let tallest = sink.usable.get() - block.line_height.get();
    for run in &mut gathered {
        let room = (tallest - run.marks.raise.abs()).max(1.0);
        if let Some(picture) = run.picture.as_mut() {
            picture.fit(available, room);
        }
    }
    let (tokens, unplaced) = tokenize_placed(&gathered);
    let tokens = super::tokens::break_overflowing(tokens, &gathered, available);

    if !unplaced.is_empty() {
        let at = crate::contracts::Length::try_new(left, "a fragment mark's left edge")?;
        for anchor in unplaced {
            sink.units.mark_next(anchor, at);
        }
    }
    if tokens.is_empty() {
        return Ok(());
    }

    pending.flush_into(cursor);

    let width_of = |token: &Token| -> f32 {
        let space = if token.space_before {
            token.space_advance
        } else {
            0.0
        };
        space + token.word_advance
    };

    let shift = std::mem::take(indent);
    let shift = shift.clamp(0.0, available.max(0.0));
    let (mut line_left, mut line_room) = (left + shift, available - shift);
    let mut line: Vec<&Token> = Vec::new();
    let mut line_width = 0.0_f32;
    for (position, token) in tokens.iter().enumerate() {
        let addition = width_of(token);
        let after = tokens.get(position + 1..).unwrap_or_default();

        let slack = if token.space_before {
            0.0
        } else {
            WORD_ROUNDOFF
        };
        if !line.is_empty()
            && (token.fresh_line
                || (!token.keep
                    && line_width + super::tokens::unbroken(token, after, addition)
                        > line_room + slack))
        {
            place_line(
                &line, line_width, &gathered, block, line_left, line_room, cursor, true, sink,
            )?;
            (line_left, line_room) = (left, available);
            line.clear();
            line_width = 0.0;
        }

        line_width += if line.is_empty() {
            token.word_advance
        } else {
            addition
        };
        line.push(token);
    }
    if !line.is_empty() {
        place_line(
            &line, line_width, &gathered, block, line_left, line_room, cursor, false, sink,
        )?;
    }
    Ok(())
}

#[must_use]
fn tallest_baseline_offset(line: &[&Token], runs: &[Run], line_height: f32) -> f32 {
    line.iter()
        .filter_map(|token| runs.get(token.run))
        .map(|run| {
            run.authored_face.as_ref().map_or_else(
                || run.face.baseline_offset(run.font_size.get(), line_height),
                |face| face.baseline_offset(run.font_size.get(), line_height),
            )
        })
        .fold(0.0_f32, f32::max)
}

#[allow(
    clippy::too_many_arguments,
    reason = "a line needs its tokens, its runs, its block's alignment, and its position; bundling them into a struct would name the same values twice"
)]
fn place_line(
    line: &[&Token],
    line_width: f32,
    runs: &[Run],
    block: &BoxStyle,
    left: f32,
    available: f32,
    cursor: &mut f32,
    wrapped: bool,
    sink: &mut crate::layout::contracts::Sink<'_>,
) -> Result<(), Error> {
    let line_width = line_width - super::tokens::hanging(line.iter().rev().copied());

    let (alignment, stretching) = block.line_alignment(wrapped);
    let (offset, stretch) =
        super::pieces::align(alignment, line, runs, available - line_width, stretching);

    record_if_line_overruns(sink, left + offset, line_width);

    let line_height = line
        .iter()
        .filter_map(|token| runs.get(token.run))
        .map(|run| run.line_height.get())
        .fold(0.0_f32, f32::max);
    let baseline_offset = tallest_baseline_offset(line, runs, line_height);
    let (line_height, baseline_offset) =
        super::marks::make_room(line, runs, line_height, baseline_offset);
    let baseline = *cursor + baseline_offset;

    let usable = sink.usable.get();
    let (ink_above, ink_below) = line
        .iter()
        .filter_map(|token| runs.get(token.run))
        .map(Run::ink_extent)
        .fold((0.0_f32, 0.0_f32), |(a, b), (above, below)| {
            (a.max(above), b.max(below))
        });
    let ink_height = ink_above + ink_below;

    let leading_is_empty = matches!(block.band, Band::Canvas);
    let (line_height, baseline, trimmed) =
        if leading_is_empty && line_height > usable && ink_height <= usable {
            (ink_height, *cursor + ink_above, line_height - ink_height)
        } else {
            (line_height, baseline, 0.0)
        };
    if trimmed > 0.0 {
        sink.trimmed_leading.0 = sink.trimmed_leading.0.saturating_add(1);
        sink.trimmed_leading.1 += trimmed;
    }

    let mut links = build_line_links(line, runs, left + offset, baseline, stretch)?;
    let mut images = Vec::new();
    let mut vectors = Vec::new();

    let pieces = assemble(line, stretch);

    let marks = token_marks(line, left + offset, stretch, *cursor)?;
    let mut fragments = Vec::new();

    let mut held_hidden_picture = false;
    let mut x = left + offset;
    for piece in pieces {
        let rules = super::marks::rules_of(&piece, runs);
        let Piece {
            run: run_index,
            text,
            positioned,
            width,
            closing_space: _,
        } = piece;
        let Some(run) = runs.get(run_index) else {
            continue;
        };
        if let Some(picture) = &run.picture {
            held_hidden_picture |= !run.marks.paints();
            if run.marks.paints() {
                let rise = run.picture_lift(picture.height());
                let (drawn, region) = picture.place(x, baseline - rise - picture.height(), sink)?;
                match drawn {
                    DrawnPicture::Image(image) => images.push(image),
                    DrawnPicture::Vector(vector) => vectors.push(vector),
                }
                links.extend(region);
            }
            x += width;
            continue;
        }
        fragments.push(fragment_of(
            run,
            text,
            (x, baseline),
            line_height,
            positioned,
            rules,
        )?);
        x += width;
    }

    let line_baseline =
        (!fragments.is_empty() || !images.is_empty() || !vectors.is_empty() || held_hidden_picture)
            .then(|| Length::try_new(baseline, "a line's baseline"))
            .transpose()?;
    let unit = FlowUnit::line_with_links(
        Length::try_new(*cursor, "the top of a line box")?,
        Length::try_new(line_height, "the height of a line box")?,
        block.band,
        fragments,
        links,
    )?
    .with_images(images)
    .with_vectors(vectors)
    .with_marks(marks)
    .with_baseline(line_baseline);
    sink.units.push(unit)?;

    *cursor += line_height;
    Ok(())
}

fn fragment_of(
    run: &Run,
    text: String,
    (x, baseline): (f32, f32),
    line_height: f32,
    positioned: Option<crate::contracts::PositionedRun>,
    rules: Option<crate::contracts::TextRules>,
) -> Result<FlowFragment, Error> {
    Ok(FlowFragment {
        text,
        x: Length::try_new(x, "placing a fragment")?,
        y: Length::try_new(baseline - run.marks.raise, "placing a fragment")?,
        line_height: Length::try_new(line_height, "placing a line")?,
        font_size: run.font_size,
        face: run.face,
        positioned,
        colour: run.colour,
        rules,
        painted: run.marks.paints(),
        tracking: run.marks.tracking,
    })
}

fn token_marks(
    line: &[&Token],
    start: f32,
    stretch: f32,
    top: f32,
) -> Result<Vec<crate::contracts::FlowMark>, Error> {
    let mut marks = Vec::new();
    let mut mark_x = start;
    for (position, token) in line.iter().enumerate() {
        if position > 0 && token.space_before {
            mark_x += token.space_advance + stretch;
        }
        for anchor in &token.marks_before {
            marks.push(crate::contracts::FlowMark {
                anchor: *anchor,
                x: Length::try_new(mark_x, "placing a fragment mark")?,
                y: Length::try_new(top, "placing a fragment mark")?,
            });
        }
        mark_x += token.word_advance;
        for anchor in &token.marks_after {
            marks.push(crate::contracts::FlowMark {
                anchor: *anchor,
                x: Length::try_new(mark_x, "placing a fragment mark")?,
                y: Length::try_new(top, "placing a fragment mark")?,
            });
        }
    }
    Ok(marks)
}

fn build_line_links(
    line: &[&Token],
    runs: &[Run],
    mut x: f32,
    baseline: f32,
    stretch: f32,
) -> Result<Vec<crate::contracts::FlowLink>, Error> {
    let mut links = Vec::new();
    for (position, token) in line.iter().enumerate() {
        if position > 0 && token.space_before {
            let width = token.space_advance + stretch;
            if let Some(owner) = token.space_owner.and_then(|index| runs.get(index)) {
                push_link_region(
                    &mut links,
                    owner,
                    token.space_positioned.as_ref(),
                    x,
                    baseline,
                    width,
                )?;
            }
            x += width;
        }
        if let Some(run) = runs.get(token.run) {
            let width = token.word_advance;
            push_link_region(
                &mut links,
                run,
                token.word_positioned.as_ref(),
                x,
                baseline,
                width,
            )?;
            x += width;
        }
    }
    Ok(links)
}

fn record_if_line_overruns(
    sink: &mut crate::layout::contracts::Sink<'_>,
    start: f32,
    advance: f32,
) {
    sink.overrun.record(start, start + advance, sink.sheet);
}
