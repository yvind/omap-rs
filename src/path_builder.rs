//! Building the paths that the formats read.

use geo_types::Coord;
use linestring2bezier::{BezierSegment, BezierString};

use crate::objects::{BezierPath, VertexMarks};

/// A path being read from a file, vertex by vertex.
#[derive(Default)]
pub(crate) struct PathBuilder {
    last: Option<Coord>,
    segments: Vec<BezierSegment>,
    marks: Vec<VertexMarks>,
}

impl PathBuilder {
    /// Goes straight to `end`, or starts there.
    pub(crate) fn line_to(&mut self, end: Coord, marks: VertexMarks) {
        self.segment_to(None, end, marks);
    }

    /// Curves to `end`. If nothing is before it, only its end is kept.
    pub(crate) fn curve_to(&mut self, handles: (Coord, Coord), end: Coord, marks: VertexMarks) {
        self.segment_to(Some(handles), end, marks);
    }

    fn segment_to(&mut self, handles: Option<(Coord, Coord)>, end: Coord, marks: VertexMarks) {
        if let Some(start) = self.last {
            self.segments.push(BezierSegment::new(start, handles, end));
        }
        self.marks.push(marks);
        self.last = Some(end);
    }

    /// The path, open, unless it has no segments.
    pub(crate) fn finish(self) -> Option<BezierPath> {
        let path = BezierPath::from_parts(BezierString::new(self.segments), self.marks, false);
        path.ok().filter(|path| !path.is_empty())
    }
}
