//! The input functions of the geometric types.
//!
//! The functions follow `geo_ops.c` of PostgreSQL 17 step by step, because the
//! brackets and the commas between the points are mostly optional.

use pgtk_sql::TargetVersion;

use super::LiteralError;
use super::builtin::{
    Checked, FloatKind, INVALID_TEXT, Refusal, float_prefix, invalid, skip_space,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GeometricType {
    Point,
    Lseg,
    Path,
    Box,
    Polygon,
    Line,
    Circle,
}

type Point = (f64, f64);

pub(super) fn check(text: &str, ty: GeometricType, version: TargetVersion) -> Checked {
    let name = match ty {
        GeometricType::Point => "point",
        GeometricType::Lseg => "lseg",
        GeometricType::Path => "path",
        GeometricType::Box => "box",
        GeometricType::Polygon => "polygon",
        GeometricType::Line => "line",
        GeometricType::Circle => "circle",
    };
    let mut reader = Reader {
        text,
        rest: text.as_bytes(),
        ty: name,
        version,
    };
    match ty {
        GeometricType::Point => {
            reader.pair()?;
        }
        GeometricType::Lseg => {
            reader.points(true, 2)?;
        }
        GeometricType::Path => reader.path()?,
        GeometricType::Box => {
            reader.points(false, 2)?;
        }
        GeometricType::Polygon => {
            let count = reader.count_pairs()?;
            reader.points(false, count)?;
        }
        GeometricType::Line => return reader.line(),
        GeometricType::Circle => reader.circle()?,
    }
    reader.end()
}

struct Reader<'t> {
    /// The whole text, for the errors.
    text: &'t str,
    rest: &'t [u8],
    ty: &'t str,
    version: TargetVersion,
}

impl Reader<'_> {
    fn error<T>(&self) -> Checked<T> {
        Err(invalid(self.ty, self.text))
    }

    fn skip_space(&mut self) {
        self.rest = skip_space(self.rest);
    }

    /// Take a character, when it is the next one.
    fn take(&mut self, byte: u8) -> bool {
        let is_next = self.rest.first() == Some(&byte);
        if is_next {
            self.rest = &self.rest[1..];
        }
        is_next
    }

    fn expect(&mut self, byte: u8) -> Checked {
        if self.take(byte) {
            Ok(())
        } else {
            self.error()
        }
    }

    fn end(&self) -> Checked {
        if self.rest.is_empty() {
            Ok(())
        } else {
            self.error()
        }
    }

    /// `single_decode`.
    fn number(&mut self) -> Checked<f64> {
        let (value, rest) = float_prefix(
            self.rest,
            FloatKind::Double,
            self.ty,
            self.text,
            self.version,
        )?;
        self.rest = skip_space(rest);
        Ok(value)
    }

    /// `pair_decode`.
    fn pair(&mut self) -> Checked<Point> {
        self.skip_space();
        let has_delimiter = self.take(b'(');
        let x = self.number()?;
        self.expect(b',')?;
        let y = self.number()?;
        if has_delimiter {
            self.expect(b')')?;
            self.skip_space();
        }
        Ok((x, y))
    }

    /// Whether the text starts with its only `(`.
    fn has_one_parenthesis(&self) -> bool {
        self.rest.iter().rposition(|byte| *byte == b'(') == Some(0)
    }

    /// `path_decode`. An open path has square brackets.
    fn points(&mut self, open_type: bool, count: usize) -> Checked<Vec<Point>> {
        let mut depth = 0;
        self.skip_space();
        let is_open = self.take(b'[');
        if is_open {
            if !open_type {
                return self.error();
            }
            depth = 1;
        } else if self.rest.first() == Some(&b'(') {
            let inner = skip_space(&self.rest[1..]);
            if inner.first() == Some(&b'(') || self.has_one_parenthesis() {
                depth = 1;
                self.rest = inner;
            }
        }
        let mut points = Vec::new();
        for _ in 0..count {
            points.push(self.pair()?);
            self.take(b',');
        }
        if depth > 0 {
            if !self.take(b')') && !(is_open && self.take(b']')) {
                return self.error();
            }
            self.skip_space();
        }
        Ok(points)
    }

    /// `pair_count`.
    fn count_pairs(&self) -> Checked<usize> {
        let commas = self.rest.iter().filter(|byte| **byte == b',').count();
        if commas % 2 == 0 {
            return self.error();
        }
        // A longer text can have too many points.
        if commas > 10_000_000 {
            return Err(Refusal::NotSure);
        }
        Ok(commas.div_ceil(2))
    }

    /// `path_in`.
    fn path(&mut self) -> Checked {
        let count = self.count_pairs()?;
        self.skip_space();
        let has_parenthesis = self.has_one_parenthesis();
        if has_parenthesis {
            self.rest = &self.rest[1..];
        }
        self.points(true, count)?;
        if has_parenthesis {
            self.expect(b')')?;
            self.skip_space();
        }
        Ok(())
    }

    /// `line_in`.
    fn line(&mut self) -> Checked {
        let specification = |detail: &str| {
            Err(LiteralError::new(
                INVALID_TEXT,
                format!("invalid line specification: {detail}"),
            )
            .into())
        };
        self.skip_space();
        if self.take(b'{') {
            let a = self.number()?;
            self.expect(b',')?;
            let b = self.number()?;
            self.expect(b',')?;
            self.number()?;
            self.expect(b'}')?;
            self.skip_space();
            self.end()?;
            if a.abs() <= EPSILON && b.abs() <= EPSILON {
                return specification("A and B cannot both be zero");
            }
            return Ok(());
        }
        let points = self.points(true, 2)?;
        self.end()?;
        let (first, second) = (points[0], points[1]);
        // The slope of a line through very large, very small or unknown numbers
        // can be out of range.
        let is_normal = |value: f64| value == 0.0 || (1e-100..1e100).contains(&value.abs());
        if ![first.0, first.1, second.0, second.1]
            .into_iter()
            .all(is_normal)
        {
            return Err(Refusal::NotSure);
        }
        if (first.0 - second.0).abs() <= EPSILON && (first.1 - second.1).abs() <= EPSILON {
            return specification("must be two distinct points");
        }
        Ok(())
    }

    /// `circle_in`.
    fn circle(&mut self) -> Checked {
        let mut depth = 0;
        self.skip_space();
        if self.take(b'<') {
            depth = 1;
        } else if self.rest.first() == Some(&b'(') {
            let inner = skip_space(&self.rest[1..]);
            if inner.first() == Some(&b'(') {
                depth = 1;
                self.rest = inner;
            }
        }
        self.pair()?;
        self.take(b',');
        if self.number()? < 0.0 {
            return self.error();
        }
        if depth > 0 {
            if !self.take(b')') && !self.take(b'>') {
                return self.error();
            }
            self.skip_space();
        }
        Ok(())
    }
}

/// `EPSILON` of `geo_decls.h`.
const EPSILON: f64 = 1.0E-06;
