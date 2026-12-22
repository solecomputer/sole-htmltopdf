use super::contracts::SvgRefusal;
use super::number::Cursor;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Matrix {
    pub(super) a: f32,
    pub(super) b: f32,
    pub(super) c: f32,
    pub(super) d: f32,
    pub(super) e: f32,
    pub(super) f: f32,
}

impl Matrix {
    pub(super) const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub(super) fn then(self, next: Self) -> Self {
        Self {
            a: self.a * next.a + self.c * next.b,
            b: self.b * next.a + self.d * next.b,
            c: self.a * next.c + self.c * next.d,
            d: self.b * next.c + self.d * next.d,
            e: self.a * next.e + self.c * next.f + self.e,
            f: self.b * next.e + self.d * next.f + self.f,
        }
    }

    pub(super) fn apply(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    pub(super) fn is_degenerate(self) -> bool {
        self.a * self.d - self.b * self.c == 0.0
    }

    pub(super) fn uniform_scale(self) -> Option<f32> {
        let first = self.a * self.a + self.b * self.b;
        let second = self.c * self.c + self.d * self.d;
        let tolerance = first.max(second) * 1e-5;
        let orthogonal = self.a * self.c + self.b * self.d;
        ((first - second).abs() <= tolerance && orthogonal.abs() <= tolerance).then(|| first.sqrt())
    }
}

#[must_use = "a refused transform must reach its caller"]
pub(super) fn parse_transform(text: &str) -> Result<Matrix, SvgRefusal> {
    let mut cursor = Cursor::new(text);
    let mut composed = Matrix::IDENTITY;
    while !cursor.is_at_end() {
        let name = cursor.name();
        if name.is_empty() || !cursor.eat('(') {
            return Err(SvgRefusal::UnsupportedValue);
        }
        let inside = cursor.until(')').ok_or(SvgRefusal::UnsupportedValue)?;
        let mut arguments = Cursor::new(inside);
        let mut numbers = Vec::new();
        while !arguments.is_at_end() {
            numbers.push(arguments.number().ok_or(SvgRefusal::UnsupportedValue)?);
        }
        let function = function_matrix(name, &numbers).ok_or(SvgRefusal::UnsupportedValue)?;
        composed = composed.then(function);
    }
    Ok(composed)
}

fn function_matrix(name: &str, numbers: &[f32]) -> Option<Matrix> {
    match (name, numbers) {
        ("matrix", [scale_x, skew_y, skew_x, scale_y, shift_x, shift_y]) => Some(Matrix {
            a: *scale_x,
            b: *skew_y,
            c: *skew_x,
            d: *scale_y,
            e: *shift_x,
            f: *shift_y,
        }),
        ("translate", [x]) => Some(translate(*x, 0.0)),
        ("translate", [x, y]) => Some(translate(*x, *y)),
        ("scale", [x]) => Some(scale(*x, *x)),
        ("scale", [x, y]) => Some(scale(*x, *y)),
        _ => None,
    }
}

fn translate(x: f32, y: f32) -> Matrix {
    Matrix {
        e: x,
        f: y,
        ..Matrix::IDENTITY
    }
}

fn scale(x: f32, y: f32) -> Matrix {
    Matrix {
        a: x,
        d: y,
        ..Matrix::IDENTITY
    }
}
