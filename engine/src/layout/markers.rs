use super::blocks::Collapse;
use super::contracts::Sink;
use super::inline::{BoxStyle, DrawnPicture, InlinePiece, Picture, Run, emit_pieces};
use crate::contracts::{
    BoxMarker, Error, FlowUnits, MarkerContent, MarkerGlyph, PlacedImage, TextAlign, Width,
};

const MARKER_GAP_EM: f32 = 0.5;

fn style_of(
    shape: Option<crate::contracts::MarkerShape>,
    authored_face: Option<crate::font::AuthoredFace>,
    item: &BoxStyle,
) -> BoxStyle {
    BoxStyle {
        lines: crate::contracts::LineLimits::default(),

        marks: crate::contracts::TextMarks::marker(shape).hidden_if(!item.marks.paints()),
        white_space: crate::contracts::WhiteSpace::Normal,
        tab_size: crate::contracts::TabSize::INITIAL,
        word_wrap: crate::contracts::WordWrap::Normal,
        link: None,
        authored_face,
        text_align: TextAlign::Left,
        text_align_last: None,
        face: item.face,
        font_size: item.font_size,
        line_height: item.line_height,
        text_indent: 0.0,
        colour: item.colour,
        surface: item.surface,
        band: item.band,
    }
}

pub(super) fn inside_pieces(marker: BoxMarker, item: &BoxStyle) -> Result<Vec<InlinePiece>, Error> {
    let mut space_run = Run::of(item, " ".to_owned());
    space_run.marks.tracking = crate::contracts::Tracking::NONE;
    let space = InlinePiece::Run(space_run);
    match marker.content {
        MarkerContent::Glyph(glyph) => {
            let style = style_of(glyph.shape, glyph.authored_face, item);
            Ok(vec![InlinePiece::Run(Run::of(&style, glyph.text)), space])
        }
        MarkerContent::Placed(image) => {
            Ok(vec![InlinePiece::Image(picture_of(image, item)), space])
        }
        MarkerContent::Pending { .. } => Err(unsettled()),
    }
}

pub(super) fn attach(
    marker: BoxMarker,
    item: &BoxStyle,
    border_left: f32,
    first_unit: usize,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    match marker.content {
        MarkerContent::Glyph(glyph) => {
            attach_glyph(glyph, item, border_left, first_unit, cursor, pending, sink)
        }
        MarkerContent::Placed(image) => {
            attach_picture(image, item, border_left, first_unit, cursor, pending, sink)
        }
        MarkerContent::Pending { .. } => Err(unsettled()),
    }
}

fn attach_glyph(
    glyph: MarkerGlyph,
    item: &BoxStyle,
    border_left: f32,
    first_unit: usize,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let style = style_of(glyph.shape, glyph.authored_face, item);
    let run = Run::of(&style, glyph.text);
    let width = run.width_of(&run.text);
    let left = border_left - MARKER_GAP_EM * item.font_size.get() - width;

    let room = width + 1.0;
    let mut pieces = vec![InlinePiece::Run(run)];
    if sink.units.len() == first_unit {
        return emit_pieces(
            &mut pieces,
            &style,
            &mut 0.0,
            left,
            room,
            cursor,
            pending,
            sink,
        );
    }
    let mut units = FlowUnits::new();
    let mut decorations = Vec::new();
    let mut own = Sink {
        units: &mut units,
        usable: sink.usable,
        sheet: sink.sheet,
        measuring: sink.measuring,
        escaped: sink.escaped,
        overrun: sink.overrun,
        refitted: sink.refitted,
        limited: sink.limited,
        breaks: None,
        decorations: &mut decorations,
        ignored_borders: sink.ignored_borders,
        flattened: sink.flattened,
        unmeasured_baselines: sink.unmeasured_baselines,
        not_enclosing: sink.not_enclosing,
        trimmed_leading: sink.trimmed_leading,
        columns: sink.columns,
    };
    emit_pieces(
        &mut pieces,
        &style,
        &mut 0.0,
        left,
        room,
        &mut 0.0,
        &mut Collapse::default(),
        &mut own,
    )?;
    let fragments = units
        .take_units()
        .into_iter()
        .flat_map(|unit| unit.into_contents().fragments)
        .collect();
    sink.units.prefix_marker(first_unit, fragments)
}

fn attach_picture(
    image: PlacedImage,
    item: &BoxStyle,
    border_left: f32,
    first_unit: usize,
    cursor: &mut f32,
    pending: &mut Collapse,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let picture = picture_of(image, item);
    let width = picture.width();
    let left = border_left - MARKER_GAP_EM * item.font_size.get() - width;
    if sink.units.len() == first_unit {
        let style = style_of(None, None, item);
        let mut pieces = vec![InlinePiece::Image(picture)];
        return emit_pieces(
            &mut pieces,
            &style,
            &mut 0.0,
            left,
            width + 1.0,
            cursor,
            pending,
            sink,
        );
    }

    if !picture.is_seen() {
        return Ok(());
    }
    let foot = sink.units.marker_foot(first_unit)?;
    let (drawn, link) = picture.place(left, foot.get() - picture.height(), sink)?;

    let DrawnPicture::Image(image) = drawn else {
        return Err(Error::InvariantBroken {
            context: "a list marker drew a vector, which only an image can be",
        });
    };
    sink.units.prefix_marker_picture(first_unit, image, link)
}

fn picture_of(image: PlacedImage, item: &BoxStyle) -> Picture {
    Picture::new(
        within_line(image, item.line_height.get()),
        None,
        Width::Auto,
        Width::Auto,
        crate::contracts::PictureStyle::default(),
        item.font_size,
    )
    .seen(&item.marks)
}

fn within_line(image: PlacedImage, line: f32) -> PlacedImage {
    if image.height <= line {
        return image;
    }
    let factor = line / image.height;
    PlacedImage {
        width: image.width * factor,
        height: line,
        acquired_scale: image.acquired_scale * factor,
        ..image
    }
}

fn unsettled() -> Error {
    Error::InvariantBroken {
        context: "a list marker picture reached layout before it was settled",
    }
}
