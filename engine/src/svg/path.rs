use super::contracts::SvgRefusal;
use super::number::Cursor;
use super::transform::Matrix;
use crate::contracts::{PathSegment, Point};

#[must_use = "a refused path must reach its caller"]
pub(super) fn parse_path(data: &str, map: Matrix) -> Result<Vec<PathSegment>, SvgRefusal> {
    let mut reader = Cursor::new(data);
    let mut out = Vec::new();
    let mut pen = Pen::default();
    let mut command: Option<char> = None;
    while !reader.is_at_end() {
        if let Some(letter) = reader.letter() {
            command = Some(letter);
        }
        let letter = command.ok_or(SvgRefusal::UnsupportedValue)?;
        if out.is_empty() && !matches!(letter, 'M' | 'm') {
            return Err(SvgRefusal::UnsupportedValue);
        }
        let relative = letter.is_ascii_lowercase();
        match letter.to_ascii_uppercase() {
            'M' => {
                let (x, y) = pair(&mut reader, relative, pen.current())?;
                pen.start(x, y);
                out.push(PathSegment::Move(point(map, x, y)?));

                command = Some(if relative { 'l' } else { 'L' });
            }
            'L' => {
                let (x, y) = pair(&mut reader, relative, pen.current())?;
                pen.move_to(x, y);
                out.push(PathSegment::Line(point(map, x, y)?));
            }
            'H' => {
                let x = single(&mut reader, relative, pen.x)?;
                pen.move_to(x, pen.y);
                out.push(PathSegment::Line(point(map, x, pen.y)?));
            }
            'V' => {
                let y = single(&mut reader, relative, pen.y)?;
                pen.move_to(pen.x, y);
                out.push(PathSegment::Line(point(map, pen.x, y)?));
            }
            'C' => {
                let [x1, y1, x2, y2, x, y] = six(&mut reader, relative, pen.current())?;
                out.push(PathSegment::Cubic(
                    point(map, x1, y1)?,
                    point(map, x2, y2)?,
                    point(map, x, y)?,
                ));
                pen.move_to(x, y);
            }
            'Q' => {
                let [qx, qy, x, y] = four(&mut reader, relative, pen.current())?;

                let (x0, y0) = pen.current();
                let c1 = (x0 + 2.0 / 3.0 * (qx - x0), y0 + 2.0 / 3.0 * (qy - y0));
                let c2 = (x + 2.0 / 3.0 * (qx - x), y + 2.0 / 3.0 * (qy - y));
                out.push(PathSegment::Cubic(
                    point(map, c1.0, c1.1)?,
                    point(map, c2.0, c2.1)?,
                    point(map, x, y)?,
                ));
                pen.move_to(x, y);
            }
            'Z' => {
                if reader.starts_number() {
                    return Err(SvgRefusal::UnsupportedValue);
                }
                out.push(PathSegment::Close);
                pen.close();
                command = None;
            }
            _ => return Err(SvgRefusal::UnsupportedValue),
        }
    }
    Ok(out)
}

#[derive(Default)]
struct Pen {
    x: f32,
    y: f32,
    start_x: f32,
    start_y: f32,
}

impl Pen {
    fn current(&self) -> (f32, f32) {
        (self.x, self.y)
    }

    fn start(&mut self, x: f32, y: f32) {
        self.move_to(x, y);
        self.start_x = x;
        self.start_y = y;
    }

    fn move_to(&mut self, x: f32, y: f32) {
        self.x = x;
        self.y = y;
    }

    fn close(&mut self) {
        self.x = self.start_x;
        self.y = self.start_y;
    }
}

pub(super) fn point(map: Matrix, x: f32, y: f32) -> Result<Point, SvgRefusal> {
    let (u, v) = map.apply(x, y);
    Point::try_new(u, v).map_err(|_| SvgRefusal::UnsupportedValue)
}

fn pair(
    reader: &mut Cursor<'_>,
    relative: bool,
    origin: (f32, f32),
) -> Result<(f32, f32), SvgRefusal> {
    let [x, y] = numbers::<2>(reader)?;
    Ok(absolute(relative, origin, x, y))
}

fn single(reader: &mut Cursor<'_>, relative: bool, origin: f32) -> Result<f32, SvgRefusal> {
    let [value] = numbers::<1>(reader)?;
    Ok(if relative { origin + value } else { value })
}

fn six(
    reader: &mut Cursor<'_>,
    relative: bool,
    origin: (f32, f32),
) -> Result<[f32; 6], SvgRefusal> {
    let [x1, y1, x2, y2, x, y] = numbers::<6>(reader)?;
    let (x1, y1) = absolute(relative, origin, x1, y1);
    let (x2, y2) = absolute(relative, origin, x2, y2);
    let (x, y) = absolute(relative, origin, x, y);
    Ok([x1, y1, x2, y2, x, y])
}

fn four(
    reader: &mut Cursor<'_>,
    relative: bool,
    origin: (f32, f32),
) -> Result<[f32; 4], SvgRefusal> {
    let [qx, qy, x, y] = numbers::<4>(reader)?;
    let (qx, qy) = absolute(relative, origin, qx, qy);
    let (x, y) = absolute(relative, origin, x, y);
    Ok([qx, qy, x, y])
}

fn absolute(relative: bool, origin: (f32, f32), x: f32, y: f32) -> (f32, f32) {
    if relative {
        (origin.0 + x, origin.1 + y)
    } else {
        (x, y)
    }
}

fn numbers<const N: usize>(reader: &mut Cursor<'_>) -> Result<[f32; N], SvgRefusal> {
    let mut values = [0.0_f32; N];
    for slot in &mut values {
        *slot = reader.number().ok_or(SvgRefusal::UnsupportedValue)?;
    }
    Ok(values)
}
