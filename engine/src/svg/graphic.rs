use super::classifier::classify;
use super::contracts::{Drawn, SvgRefusal, SvgVerdict, UnmetPresentation};
use super::number::Cursor;
use super::path::{parse_path, point};
use super::transform::{Matrix, parse_transform};
use crate::contracts::{
    LineCap, LineJoin, PathSegment, Rgb, VectorGraphic, VectorShape, VectorStroke, ViewBox,
};
use crate::css::{SpecifiedColour, paint_colour};
use crate::dom::Node;

const DEFAULT_WIDTH: f32 = 300.0;

const DEFAULT_HEIGHT: f32 = 150.0;

const KAPPA: f32 = 0.552_2;

const PX_PER_PT: f32 = 4.0 / 3.0;

#[must_use = "a refused graphic must reach its caller"]
pub(crate) fn graphic(root: &Node, current: Rgb) -> Result<Drawn, SvgRefusal> {
    if let SvgVerdict::Refused(refusal) = classify(root) {
        return Err(refusal);
    }
    let view = view_box(root)?;
    let (width, height) = intrinsic_size(root, view)?;
    let mut drawing = Drawing::default();
    let paint = Paint::initial().inherit(root)?;
    draw_children(root, Matrix::IDENTITY, &paint, current, &mut drawing)?;
    let graphic = VectorGraphic::drawn(width, height, view, drawing.shapes)
        .map_err(|_| SvgRefusal::UnsupportedValue)?;
    Ok(Drawn {
        graphic,
        unmet: drawing.unmet,
    })
}

#[derive(Default)]
struct Drawing {
    shapes: Vec<VectorShape>,
    unmet: Vec<UnmetPresentation>,
}

impl Drawing {
    fn note(&mut self, unmet: UnmetPresentation) {
        if !self.unmet.contains(&unmet) {
            self.unmet.push(unmet);
        }
    }
}

#[derive(Clone)]
struct Paint {
    fill: Option<SpecifiedColour>,
    stroke: Option<SpecifiedColour>,
    stroke_width: f32,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f32,
    even_odd: bool,
    urls: UrlPaints,
    dashed: bool,
}

#[derive(Clone, Copy, Default)]
struct UrlPaints {
    fill: bool,
    stroke: bool,
}

impl Paint {
    fn initial() -> Self {
        Self {
            fill: Some(SpecifiedColour::Explicit(Rgb::from_bytes(0, 0, 0))),
            stroke: None,
            stroke_width: 1.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 4.0,
            even_odd: false,
            urls: UrlPaints::default(),
            dashed: false,
        }
    }

    fn inherit(self, node: &Node) -> Result<Self, SvgRefusal> {
        let mut paint = self;
        if let Some(value) = node.attr("fill") {
            paint.fill = paint_value(&value)?;
            paint.urls.fill = is_url(&value);
        }
        if let Some(value) = node.attr("stroke") {
            paint.stroke = paint_value(&value)?;
            paint.urls.stroke = is_url(&value);
        }
        if let Some(value) = node.attr("stroke-width") {
            paint.stroke_width = plain_number(&value)?;
        }
        if let Some(value) = node.attr("stroke-linecap") {
            paint.cap = match value.trim() {
                "butt" => LineCap::Butt,
                "round" => LineCap::Round,
                "square" => LineCap::Square,
                _ => return Err(SvgRefusal::UnsupportedValue),
            };
        }
        if let Some(value) = node.attr("stroke-linejoin") {
            paint.join = match value.trim() {
                "miter" => LineJoin::Miter,
                "round" => LineJoin::Round,
                "bevel" => LineJoin::Bevel,
                _ => return Err(SvgRefusal::UnsupportedValue),
            };
        }
        if let Some(value) = node.attr("stroke-miterlimit") {
            let limit = plain_number(&value)?;
            if limit < 1.0 {
                return Err(SvgRefusal::UnsupportedValue);
            }
            paint.miter_limit = limit;
        }
        if let Some(value) = node.attr("fill-rule") {
            paint.even_odd = match value.trim() {
                "nonzero" => false,
                "evenodd" => true,
                _ => return Err(SvgRefusal::UnsupportedValue),
            };
        }

        if let Some(value) = node.attr("stroke-dasharray") {
            paint.dashed = value.trim() != "none";
        }
        Ok(paint)
    }
}

fn is_url(value: &str) -> bool {
    value.trim().starts_with("url(")
}

fn paint_value(value: &str) -> Result<Option<SpecifiedColour>, SvgRefusal> {
    let trimmed = value.trim();
    if trimmed == "none" || is_url(trimmed) {
        return Ok(None);
    }
    paint_colour(trimmed)
        .map(Some)
        .ok_or(SvgRefusal::UnsupportedValue)
}

fn plain_number(value: &str) -> Result<f32, SvgRefusal> {
    let mut cursor = Cursor::new(value);
    let number = cursor.number().ok_or(SvgRefusal::UnsupportedValue)?;
    if !cursor.is_at_end() {
        return Err(SvgRefusal::UnsupportedValue);
    }
    Ok(number)
}

#[must_use]
pub(crate) fn names_the_drawing(name: &str, below_root: bool) -> bool {
    let family = ["clip", "fill", "marker", "mask", "stroke", "transform"]
        .iter()
        .any(|prefix| name.starts_with(prefix));
    let exact = matches!(
        name,
        "all"
            | "cx"
            | "cy"
            | "d"
            | "filter"
            | "isolation"
            | "mix-blend-mode"
            | "opacity"
            | "paint-order"
            | "points"
            | "r"
            | "rx"
            | "ry"
            | "shape-rendering"
            | "vector-effect"
            | "visibility"
            | "x"
            | "y"
    );
    let geometry_below_root = below_root && matches!(name, "height" | "width");
    family || exact || geometry_below_root
}

fn draw_children(
    parent: &Node,
    map: Matrix,
    paint: &Paint,
    current: Rgb,
    drawing: &mut Drawing,
) -> Result<(), SvgRefusal> {
    for child in parent.children.borrow().iter() {
        if child.tag().is_none() {
            continue;
        }
        match child.tag() {
            Some("g") => {
                let inner = map.then(own_transform(child)?);

                let child_paint = paint.clone().inherit(child)?;
                draw_children(child, inner, &child_paint, current, drawing)?;
            }
            Some(shape) => {
                let own = map.then(own_transform(child)?);

                let child_paint = paint.clone().inherit(child)?;
                draw_shape(child, shape, own, &child_paint, current, drawing)?;
            }
            None => {}
        }
    }
    Ok(())
}

fn own_transform(node: &Node) -> Result<Matrix, SvgRefusal> {
    match node.attr("transform") {
        Some(value) => parse_transform(&value),
        None => Ok(Matrix::IDENTITY),
    }
}

fn draw_shape(
    node: &Node,
    name: &str,
    map: Matrix,
    paint: &Paint,
    current: Rgb,
    drawing: &mut Drawing,
) -> Result<(), SvgRefusal> {
    if map.is_degenerate() {
        return Ok(());
    }
    let stroke = match paint.stroke {
        Some(colour) => stroke_of(paint, colour.resolve(current), map)?,
        None => None,
    };
    let Some(segments) = geometry(node, name, map)? else {
        return Ok(());
    };

    if stroke.is_some() && paint.dashed {
        drawing.note(UnmetPresentation::DashedStrokeDrawnSolid);
    }
    if (paint.fill.is_none() && paint.urls.fill)
        || (stroke.is_none() && paint.urls.stroke && paint.stroke_width > 0.0)
    {
        drawing.note(UnmetPresentation::UrlPaintNotPainted);
    }
    let fill = paint.fill.map(|colour| colour.resolve(current));
    if fill.is_none() && stroke.is_none() {
        return Ok(());
    }
    let shape = VectorShape::try_new(segments, fill, stroke, paint.even_odd)
        .map_err(|_| SvgRefusal::UnsupportedValue)?;
    drawing.shapes.push(shape);
    Ok(())
}

fn stroke_of(paint: &Paint, colour: Rgb, map: Matrix) -> Result<Option<VectorStroke>, SvgRefusal> {
    if paint.stroke_width < 0.0 {
        return Err(SvgRefusal::UnsupportedValue);
    }
    if paint.stroke_width == 0.0 {
        return Ok(None);
    }
    let scale = map.uniform_scale().ok_or(SvgRefusal::UnsupportedValue)?;
    VectorStroke::try_new(
        paint.stroke_width * scale,
        colour,
        paint.cap,
        paint.join,
        paint.miter_limit,
    )
    .map(Some)
    .map_err(|_| SvgRefusal::UnsupportedValue)
}

fn view_box(root: &Node) -> Result<Option<ViewBox>, SvgRefusal> {
    let Some(value) = root.attr("viewBox") else {
        return Ok(None);
    };
    let mut cursor = Cursor::new(&value);
    let min_x = number_or_refuse(&mut cursor)?;
    let min_y = number_or_refuse(&mut cursor)?;
    let width = number_or_refuse(&mut cursor)?;
    let height = number_or_refuse(&mut cursor)?;
    if !cursor.is_at_end() {
        return Err(SvgRefusal::UnsupportedValue);
    }
    ViewBox::try_new(min_x, min_y, width, height)
        .map(Some)
        .map_err(|_| SvgRefusal::UnsupportedValue)
}

fn intrinsic_size(root: &Node, view: Option<ViewBox>) -> Result<(f32, f32), SvgRefusal> {
    let width = length_attr(root, "width")?;
    let height = length_attr(root, "height")?;

    let ratio = view.map(|view| view.height() / view.width());
    let (width, height) = match (width, height, ratio) {
        (Some(width), Some(height), _) => (width, height),
        (Some(width), None, Some(ratio)) => (width, width * ratio),
        (Some(width), None, None) => (width, DEFAULT_HEIGHT),
        (None, Some(height), Some(ratio)) => (height / ratio, height),
        (None, Some(height), None) => (DEFAULT_WIDTH, height),
        (None, None, Some(ratio)) => (DEFAULT_WIDTH, DEFAULT_WIDTH * ratio),
        (None, None, None) => (DEFAULT_WIDTH, DEFAULT_HEIGHT),
    };
    if width > 0.0 && height > 0.0 {
        Ok((width, height))
    } else {
        Err(SvgRefusal::UnsupportedValue)
    }
}

fn length_attr(node: &Node, name: &str) -> Result<Option<f32>, SvgRefusal> {
    let Some(value) = node.attr(name) else {
        return Ok(None);
    };
    let mut cursor = Cursor::new(&value);
    let number = number_or_refuse(&mut cursor)?;
    let unit = cursor.name();
    if !cursor.is_at_end() {
        return Err(SvgRefusal::UnsupportedValue);
    }
    match unit {
        "" | "px" => Ok(Some(number)),
        "pt" => Ok(Some(number * PX_PER_PT)),
        _ => Err(SvgRefusal::UnsupportedValue),
    }
}

fn number_or_refuse(cursor: &mut Cursor<'_>) -> Result<f32, SvgRefusal> {
    cursor.number().ok_or(SvgRefusal::UnsupportedValue)
}

fn length_or_zero(node: &Node, name: &str) -> Result<f32, SvgRefusal> {
    Ok(length_attr(node, name)?.unwrap_or(0.0))
}

fn is_drawn_extent(value: f32) -> Result<bool, SvgRefusal> {
    if value < 0.0 {
        Err(SvgRefusal::UnsupportedValue)
    } else {
        Ok(value > 0.0)
    }
}

fn geometry(node: &Node, name: &str, map: Matrix) -> Result<Option<Vec<PathSegment>>, SvgRefusal> {
    match name {
        "rect" => rect(node, map),
        "circle" => {
            let cx = length_or_zero(node, "cx")?;
            let cy = length_or_zero(node, "cy")?;
            let radius = length_or_zero(node, "r")?;
            ellipse(cx, cy, radius, radius, map)
        }
        "ellipse" => {
            let cx = length_or_zero(node, "cx")?;
            let cy = length_or_zero(node, "cy")?;
            let rx = length_or_zero(node, "rx")?;
            let ry = length_or_zero(node, "ry")?;
            ellipse(cx, cy, rx, ry, map)
        }
        "polygon" => points(node, true, map),
        "polyline" => points(node, false, map),
        "path" => path(node, map),
        _ => Err(SvgRefusal::UnsupportedElement),
    }
}

fn rect(node: &Node, map: Matrix) -> Result<Option<Vec<PathSegment>>, SvgRefusal> {
    let x = length_or_zero(node, "x")?;
    let y = length_or_zero(node, "y")?;
    let width = length_or_zero(node, "width")?;
    let height = length_or_zero(node, "height")?;
    if !is_drawn_extent(width)? || !is_drawn_extent(height)? {
        return Ok(None);
    }
    let corners = [
        (x, y),
        (x + width, y),
        (x + width, y + height),
        (x, y + height),
    ];
    outline(&corners, true, map).map(Some)
}

fn ellipse(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    map: Matrix,
) -> Result<Option<Vec<PathSegment>>, SvgRefusal> {
    if !is_drawn_extent(rx)? || !is_drawn_extent(ry)? {
        return Ok(None);
    }
    let kx = KAPPA * rx;
    let ky = KAPPA * ry;
    let at = |x: f32, y: f32| point(map, x, y);
    let segments = vec![
        PathSegment::Move(at(cx + rx, cy)?),
        PathSegment::Cubic(
            at(cx + rx, cy + ky)?,
            at(cx + kx, cy + ry)?,
            at(cx, cy + ry)?,
        ),
        PathSegment::Cubic(
            at(cx - kx, cy + ry)?,
            at(cx - rx, cy + ky)?,
            at(cx - rx, cy)?,
        ),
        PathSegment::Cubic(
            at(cx - rx, cy - ky)?,
            at(cx - kx, cy - ry)?,
            at(cx, cy - ry)?,
        ),
        PathSegment::Cubic(
            at(cx + kx, cy - ry)?,
            at(cx + rx, cy - ky)?,
            at(cx + rx, cy)?,
        ),
        PathSegment::Close,
    ];
    Ok(Some(segments))
}

fn points(node: &Node, close: bool, map: Matrix) -> Result<Option<Vec<PathSegment>>, SvgRefusal> {
    let Some(value) = node.attr("points") else {
        return Ok(None);
    };
    let mut cursor = Cursor::new(&value);
    let mut corners = Vec::new();
    while !cursor.is_at_end() {
        let x = number_or_refuse(&mut cursor)?;
        let y = number_or_refuse(&mut cursor)?;
        corners.push((x, y));
    }
    if corners.len() < 2 {
        return Ok(None);
    }
    outline(&corners, close, map).map(Some)
}

fn path(node: &Node, map: Matrix) -> Result<Option<Vec<PathSegment>>, SvgRefusal> {
    let Some(data) = node.attr("d") else {
        return Ok(None);
    };
    let segments = parse_path(&data, map)?;
    Ok((!segments.is_empty()).then_some(segments))
}

fn outline(
    corners: &[(f32, f32)],
    close: bool,
    map: Matrix,
) -> Result<Vec<PathSegment>, SvgRefusal> {
    let mut segments = Vec::with_capacity(corners.len() + 1);
    for (index, &(x, y)) in corners.iter().enumerate() {
        let mapped = point(map, x, y)?;
        segments.push(if index == 0 {
            PathSegment::Move(mapped)
        } else {
            PathSegment::Line(mapped)
        });
    }
    if close {
        segments.push(PathSegment::Close);
    }
    Ok(segments)
}
