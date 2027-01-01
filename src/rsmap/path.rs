//! Paths as SVG path data.
//!
//! Coordinates that are whole thousandths of a millimetre, as those of the other
//! formats are, are written as offsets from the vertex before with `l` and `c`,
//! and added up as whole numbers, so that they read back exactly. Others are written
//! in full with `L` and `C`.

use std::fmt::Write as _;

use geo_types::Coord;
use serde::{Deserialize, Serialize};

use crate::objects::{BezierPath, BezierSegment, BezierString, VertexMarks};

/// Thousandths in a millimetre.
const PER_MM: f64 = 1000.;
/// Beyond this a thousandth is not exact.
const MAX_THOUSANDTHS: f64 = 1e12;

/// A coordinate as `[x, y]`.
pub(super) type Xy = [f64; 2];

pub(super) fn xy(coord: Coord) -> Xy {
    [coord.x, coord.y]
}

pub(super) fn coord([x, y]: Xy) -> Coord {
    Coord { x, y }
}

/// The paths of an object, one after the other. An empty one is an `M` alone.
#[derive(Serialize, Deserialize)]
pub(super) struct Paths {
    pub(super) path: String,
    #[serde(default, skip_serializing_if = "Marks::is_empty")]
    pub(super) marks: Marks,
}

/// The vertices with each mark, counted from 0 through all the paths of the object.
/// A gap goes from its vertex to the next.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Marks {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    corners: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dash_points: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    gaps: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    left_border_gaps: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    right_border_gaps: Vec<usize>,
}

impl Marks {
    pub(super) fn is_empty(&self) -> bool {
        self.corners.is_empty()
            && self.dash_points.is_empty()
            && self.gaps.is_empty()
            && self.left_border_gaps.is_empty()
            && self.right_border_gaps.is_empty()
    }

    fn add(&mut self, vertex: usize, marks: VertexMarks) {
        for (is_marked, vertices) in [
            (marks.is_corner, &mut self.corners),
            (marks.is_dash_point, &mut self.dash_points),
            (marks.gap.line, &mut self.gaps),
            (marks.gap.left_border, &mut self.left_border_gaps),
            (marks.gap.right_border, &mut self.right_border_gaps),
        ] {
            if is_marked {
                vertices.push(vertex);
            }
        }
    }

    /// The marks of each of `count` vertices.
    fn of_vertices(&self, count: usize) -> crate::Result<Vec<VertexMarks>> {
        let mut all = vec![VertexMarks::NONE; count];
        let mut set = |vertices: &[usize], mark: fn(&mut VertexMarks)| {
            vertices.iter().try_for_each(|&vertex| {
                all.get_mut(vertex)
                    .map(mark)
                    .ok_or(crate::Error::InvalidBezierPath)
            })
        };
        set(&self.corners, |marks| marks.is_corner = true)?;
        set(&self.dash_points, |marks| marks.is_dash_point = true)?;
        set(&self.gaps, |marks| marks.gap.line = true)?;
        set(&self.left_border_gaps, |marks| {
            marks.gap.left_border = true;
        })?;
        set(&self.right_border_gaps, |marks| {
            marks.gap.right_border = true;
        })?;
        Ok(all)
    }
}

/// `coord` in whole thousandths, if it is.
fn thousandths(coord: Coord) -> Option<[i64; 2]> {
    let whole = |mm: f64| {
        let thousandths = (mm * PER_MM).round();
        let is_exact = thousandths.abs() < MAX_THOUSANDTHS && thousandths / PER_MM == mm;
        is_exact.then_some(thousandths as i64)
    };
    Some([whole(coord.x)?, whole(coord.y)?])
}

/// SVG path data being written.
#[derive(Default)]
struct Writer {
    data: String,
    command: char,
    /// Whether the last number has a decimal point, so that one more starts another.
    has_point: bool,
    number: String,
}

impl Writer {
    /// Starts a command. One like the last is not written again.
    fn command(&mut self, command: char) {
        if self.command != command {
            self.data.push(command);
            self.command = command;
        }
    }

    /// Writes `self.number` with a space only where the last one would go on.
    fn put(&mut self) {
        let number = match self.number.strip_prefix("0.") {
            Some(_) => &self.number[1..],
            None if self.number.starts_with("-0.") => {
                self.number.remove(1);
                &self.number
            }
            None => &self.number,
        };
        let is_first = self.data.ends_with(|last: char| last.is_ascii_alphabetic());
        let goes_on = match number.as_bytes().first() {
            Some(b'-') => false,
            Some(b'.') => !self.has_point,
            _ => true,
        };
        if goes_on && !is_first {
            self.data.push(' ');
        }
        self.data.push_str(number);
        self.has_point = number.contains('.');
    }

    fn mm(&mut self, coord: Coord) {
        for number in xy(coord) {
            self.number.clear();
            let _infallible = write!(self.number, "{number}");
            self.put();
        }
    }

    /// How far `to` is from `from`, both in thousandths.
    fn offset(&mut self, from: [i64; 2], to: [i64; 2]) {
        for (from, to) in from.into_iter().zip(to) {
            let offset = to - from;
            let (whole, rest) = (offset.unsigned_abs() / 1000, offset.unsigned_abs() % 1000);
            let sign = if offset < 0 { "-" } else { "" };
            self.number.clear();
            let _infallible = write!(self.number, "{sign}{whole}");
            if rest != 0 {
                let _infallible = write!(self.number, ".{rest:03}");
                let len = self.number.trim_end_matches('0').len();
                self.number.truncate(len);
            }
            self.put();
        }
    }

    fn path(&mut self, path: &BezierPath) {
        self.command = ' ';
        self.command('M');
        let mut segments = path.geometry().segments().peekable();
        if let Some(first) = segments.peek() {
            self.mm(first.start());
        }
        for segment in segments {
            let (start, end) = (segment.start(), segment.end());
            let handles = segment.handles();
            let command = if handles.is_some() { 'c' } else { 'l' };
            let to = handles
                .into_iter()
                .flat_map(<[Coord; 2]>::from)
                .chain([end]);
            let whole: Option<Vec<_>> = to.clone().map(thousandths).collect();
            if let Some((from, whole)) = thousandths(start).zip(whole) {
                self.command(command);
                for to in whole {
                    self.offset(from, to);
                }
            } else {
                self.command(command.to_ascii_uppercase());
                for to in to {
                    self.mm(to);
                }
            }
        }
        if path.is_closed() {
            self.command('z');
        }
    }
}

/// SVG path data being read.
struct Reader<'a> {
    rest: &'a str,
}

impl<'a> Reader<'a> {
    /// The next command, or `None` if a number or nothing is next.
    fn command(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start_matches([' ', ',']);
        let next = self.rest.chars().next();
        let command = next.filter(char::is_ascii_alphabetic)?;
        self.rest = &self.rest[1..];
        Some(command)
    }

    /// The digits of the next number, with its sign and point.
    fn number(&mut self) -> crate::Result<&'a str> {
        let rest = self.rest.trim_start_matches([' ', ',']);
        let mut has_point = false;
        let end = rest.bytes().enumerate().position(|(index, byte)| {
            let is_second_point = byte == b'.' && std::mem::replace(&mut has_point, true);
            let goes_on = byte.is_ascii_digit() || byte == b'.' || (index == 0 && byte == b'-');
            is_second_point || !goes_on
        });
        // Only ASCII is before the end.
        let (number, rest) = rest.split_at(end.unwrap_or(rest.len()));
        self.rest = rest;
        if number.is_empty() {
            return Err(crate::Error::InvalidBezierPath);
        }
        Ok(number)
    }

    fn mm(&mut self) -> crate::Result<Coord> {
        let mut number = || {
            let number = self.number()?.parse::<f64>();
            number.map_err(|_error| crate::Error::InvalidBezierPath)
        };
        Ok(Coord {
            x: number()?,
            y: number()?,
        })
    }

    /// The coordinate an offset from `from` goes to.
    fn offset(&mut self, from: Coord) -> crate::Result<Coord> {
        let offset = self.mm()?;
        // Both are thousandths but for a rounding error.
        let add =
            |from: f64, offset: f64| ((from * PER_MM).round() + (offset * PER_MM).round()) / PER_MM;
        Ok(Coord {
            x: add(from.x, offset.x),
            y: add(from.y, offset.y),
        })
    }
}

/// A path being read: where it is, and what of it there is.
#[derive(Default)]
struct Subpath {
    at: Option<Coord>,
    segments: Vec<BezierSegment>,
    is_closed: bool,
}

impl Paths {
    pub(super) fn of<'a>(paths: impl IntoIterator<Item = &'a BezierPath>) -> Self {
        let mut writer = Writer::default();
        let mut marks = Marks::default();
        let mut vertex = 0;
        for path in paths {
            writer.path(path);
            for of_vertex in path.vertex_marks() {
                marks.add(vertex, *of_vertex);
                vertex += 1;
            }
        }
        Self {
            path: writer.data,
            marks,
        }
    }

    pub(super) fn into_paths(self) -> crate::Result<Vec<BezierPath>> {
        let invalid = || crate::Error::InvalidBezierPath;
        let mut reader = Reader { rest: &self.path };
        let mut subpaths: Vec<Subpath> = Vec::new();
        let mut command = None;
        while !reader.rest.is_empty() {
            let new = reader.command();
            if new == Some('M') {
                let is_empty = reader.rest.is_empty() || reader.rest.starts_with('M');
                subpaths.push(Subpath {
                    at: (!is_empty).then(|| reader.mm()).transpose()?,
                    ..Subpath::default()
                });
                command = None;
                continue;
            }
            command = new.or(command);
            let subpath = subpaths.last_mut().ok_or_else(invalid)?;
            let start = subpath.at.filter(|_| !subpath.is_closed);
            let start = start.ok_or_else(invalid)?;
            let (handles, end) = match command {
                Some('l') => (None, reader.offset(start)?),
                Some('L') => (None, reader.mm()?),
                Some('c') => (
                    Some((reader.offset(start)?, reader.offset(start)?)),
                    reader.offset(start)?,
                ),
                Some('C') => (Some((reader.mm()?, reader.mm()?)), reader.mm()?),
                Some('z') => {
                    subpath.is_closed = true;
                    continue;
                }
                _ => return Err(invalid()),
            };
            let segment = BezierSegment::new(start, handles, end);
            subpath.segments.push(segment);
            subpath.at = Some(end);
        }

        let counts = subpaths.iter().map(|subpath| match subpath.segments.len() {
            0 => 0,
            segments => segments + 1,
        });
        let mut marks = self.marks.of_vertices(counts.clone().sum())?;
        let counts: Vec<_> = counts.collect();
        let mut paths = Vec::with_capacity(subpaths.len());
        for (subpath, count) in subpaths.into_iter().zip(counts) {
            if count == 0 && subpath.at.is_some() {
                return Err(invalid());
            }
            let rest = marks.split_off(count);
            let own = std::mem::replace(&mut marks, rest);
            let geometry = BezierString::new(subpath.segments);
            paths.push(BezierPath::from_parts(geometry, own, subpath.is_closed)?);
        }
        Ok(paths)
    }

    /// The path of what has only one.
    pub(super) fn into_path(self) -> crate::Result<BezierPath> {
        let mut paths = self.into_paths()?;
        let path = paths.pop().filter(|_| paths.is_empty());
        path.ok_or(crate::Error::InvalidBezierPath)
    }
}

/// Whether every number of `path` is finite.
pub(super) fn is_finite(path: &BezierPath) -> bool {
    let is_finite = |at: Coord| at.x.is_finite() && at.y.is_finite();
    path.geometry().segments().all(|segment| {
        let handles = segment.handles();
        is_finite(segment.start())
            && is_finite(segment.end())
            && handles.is_none_or(|(a, b)| is_finite(a) && is_finite(b))
    })
}

#[cfg(test)]
mod tests {
    use super::Paths;
    use crate::objects::{BezierPath, BezierSegment, BezierString, VertexMarks};
    use geo_types::Coord;

    fn path(points: &[(f64, f64)]) -> BezierPath {
        let coords = points.iter().map(|&(x, y)| Coord { x, y });
        geo_types::LineString::new(coords.collect()).into()
    }

    #[test]
    fn paths_are_short_svg_path_data() {
        let square = path(&[(0., 0.), (0.5, -0.25), (12., 3.), (12., 3.04), (0., 0.)]);
        let curve = BezierSegment::new(
            Coord { x: 1., y: 1. },
            Some((Coord { x: 1.1, y: 1. }, Coord { x: 1.5, y: 1.5 })),
            Coord { x: 2., y: 0. },
        );
        let curve = BezierPath::new(BezierString::new(vec![curve]), vec![VertexMarks::NONE; 2]);
        let curve = curve.expect("a path");
        let written = Paths::of([&square, &BezierPath::empty(), &curve]).path;
        assert_eq!(
            written,
            "M0 0l.5-.25 11.5 3.25 0 .04-12-3.04zMM1 1c.1 0 .5.5 1-1"
        );
    }

    #[test]
    fn coordinates_read_back_exactly_whatever_they_are() {
        // Whole thousandths, and what turning and scaling leaves.
        let mut points = Vec::new();
        for i in 0..2000 {
            let i = f64::from(i);
            points.push((
                (i * 7919.) % 90001. / 1000.,
                -(i * 104_729.) % 70001. / 1000.,
            ));
            if i % 5. == 0. {
                points.push(((i * 0.77).sin() * 300., i.sqrt() / 1e7));
            }
        }
        points.extend([(1e300, -1e-300), (0.1 + 0.2, 1e13), (-0.001, 0.)]);
        let path = path(&points);
        let read = Paths::of([&path]).into_path().expect("reads");
        assert!(read == path);
    }

    #[test]
    fn data_that_is_no_path_is_refused() {
        for data in [
            "",
            "l1 1",
            "M1",
            "M1 1",
            "M1 1l2",
            "M1 1q1 1",
            "M0 0l1 1z1 1",
            "M0 0l1 1z",
            "M0 0l1é",
        ] {
            let paths = Paths {
                path: data.to_owned(),
                marks: Default::default(),
            };
            assert!(paths.into_path().is_err(), "{data}");
        }
    }
}
