mod area_object;
mod ids;
mod line_object;
mod point_object;
mod rectangle_object;
mod text_object;

mod map_object;
mod map_objects;

use crate::Transformable;
use geo_types::{Coord, LineString};
use indexmap::IndexMap;
pub use linestring2bezier::{BezierSegment, BezierString};
use std::sync::LazyLock;

pub use area_object::{AreaObject, BezierPolygon, PatternRotation};
pub use line_object::LineObject;
pub use point_object::PointObject;
pub use rectangle_object::RectangleObject;
pub use text_object::{HorizontalAlign, TextGeometry, TextObject, VerticalAlign, WrapBox};

pub use ids::ObjectKind;
pub use map_object::MapObject;
#[cfg(feature = "rsmap")]
pub(crate) use map_objects::Placed;
pub use map_objects::{MapObjects, ObjectId};

use super::{Error, Result};

/// The tags of an object, in the order they were added. Boxed, as most objects have
/// none: changing them allocates, reading does not.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Tags(Option<Box<IndexMap<String, String>>>);

impl std::ops::Deref for Tags {
    type Target = IndexMap<String, String>;

    fn deref(&self) -> &Self::Target {
        static NONE: LazyLock<IndexMap<String, String>> = LazyLock::new(IndexMap::new);
        self.0.as_deref().unwrap_or(&NONE)
    }
}

impl std::ops::DerefMut for Tags {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.get_or_insert_with(Box::default)
    }
}

impl Tags {
    /// Whether there are no tags.
    pub fn is_empty(&self) -> bool {
        (**self).is_empty()
    }
}

/// No tags are equal to tags that were all removed.
impl PartialEq for Tags {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for Tags {}

/// The parts of a line that are not drawn between a vertex and the next. OCAD
/// calls it a virtual gap: the path goes on, but its symbol is not drawn there.
///
/// On the ring of an area it is a gap in the border.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VirtualGap {
    /// The line itself.
    pub line: bool,
    /// The border on its left, seen along the path.
    pub left_border: bool,
    /// The border on its right, seen along the path.
    pub right_border: bool,
}

impl VirtualGap {
    /// Everything is drawn.
    pub const NONE: Self = Self {
        line: false,
        left_border: false,
        right_border: false,
    };
    /// Nothing is drawn, as OCAD cuts a line.
    pub const ALL: Self = Self {
        line: true,
        left_border: true,
        right_border: true,
    };

    /// The same gap, seen along the reversed path.
    const fn reversed(self) -> Self {
        Self {
            line: self.line,
            left_border: self.right_border,
            right_border: self.left_border,
        }
    }
}

/// How a line symbol treats a vertex of a path.
///
/// Mapper has one kind of dash point, which does both: it takes the line's dash
/// symbol, and the dashes are fitted to it. OCAD has a kind for each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VertexMarks {
    /// The dash symbol of the line, which OCAD calls its corner symbol, is
    /// drawn here.
    pub is_corner: bool,
    /// The dashes of the line are fitted to this vertex.
    pub is_dash_point: bool,
    /// The gap from this vertex to the next. Has no effect at the end of an open
    /// path.
    #[cfg_attr(feature = "serde", serde(default))]
    pub gap: VirtualGap,
}

impl VertexMarks {
    /// A vertex like any other.
    pub const NONE: Self = Self {
        is_corner: false,
        is_dash_point: false,
        gap: VirtualGap::NONE,
    };
    /// Only the corner mark.
    pub const CORNER: Self = Self {
        is_corner: true,
        is_dash_point: false,
        gap: VirtualGap::NONE,
    };
    /// Only the dash point mark.
    pub const DASH_POINT: Self = Self {
        is_corner: false,
        is_dash_point: true,
        gap: VirtualGap::NONE,
    };
    /// Both marks, as a dash point in Mapper.
    pub const CORNER_AND_DASH_POINT: Self = Self {
        is_corner: true,
        is_dash_point: true,
        gap: VirtualGap::NONE,
    };

    /// Whether the vertex is a corner or a dash point.
    pub const fn is_marked(self) -> bool {
        self.is_corner || self.is_dash_point
    }

    /// Whether the vertex is a corner or a dash point, but not both.
    pub const fn is_single(self) -> bool {
        self.is_corner != self.is_dash_point
    }

    /// The same marks with `gap` after the vertex.
    pub const fn with_gap(self, gap: VirtualGap) -> Self {
        Self { gap, ..self }
    }
}

/// A mixed straight/cubic Bézier path with [`VertexMarks`] on its vertices.
///
/// A nonempty path has marks for the start of every segment, followed by those
/// of the final segment's end. Consequently, a nonempty path with `n` segments
/// always has `n + 1` marks. An empty path has no vertices and no marks. For a
/// closed path, the first and final entries describe the same seam vertex and
/// have the same value.
///
/// A closed path has its ends in the same place, but a path with its ends in
/// the same place is not always closed: a line can end where it started. See
/// [`Self::is_closed`].
///
/// The path is the geometry stored by line and area objects.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct BezierPath {
    /// The straight and cubic segments forming the path.
    pub(crate) geometry: BezierString,
    /// The marks of each path vertex. Boxed to leave room
    /// for `is_closed`, as a map has a path or more per object.
    pub(crate) vertex_marks: Box<[VertexMarks]>,
    pub(crate) is_closed: bool,
}

/// Two paths are equal if their coordinates and dash points are, and both or
/// neither are closed.
impl PartialEq for BezierPath {
    fn eq(&self, other: &Self) -> bool {
        self.is_closed == other.is_closed
            && self.vertex_marks == other.vertex_marks
            && self.num_segments() == other.num_segments()
            && self.geometry.segments().zip(other.geometry.segments()).all(
                |segments| match segments {
                    (BezierSegment::Line(a), BezierSegment::Line(b)) => a == b,
                    (BezierSegment::Bezier(a), BezierSegment::Bezier(b)) => {
                        (a.start, a.handle1, a.handle2, a.end)
                            == (b.start, b.handle1, b.handle2, b.end)
                    }
                    _ => false,
                },
            )
    }
}

impl BezierPath {
    /// Build a path from its geometry and the marks of its vertices. It is closed
    /// if its ends are in the same place, see [`Self::open`].
    ///
    /// Empty geometry must have no marks. Otherwise there must be marks for
    /// every segment start plus those of the final segment end, adjacent
    /// segments must be connected, and the two copies of a closed path's seam
    /// marks must agree.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidBezierPath`] when an invariant is not upheld.
    pub fn new(geometry: BezierString, vertex_marks: Vec<VertexMarks>) -> Result<Self> {
        let is_closed = ends_meet(&geometry);
        Self::from_parts(geometry, vertex_marks, is_closed)
    }

    /// Build a path from what [`Self::into_parts`] returned. Unlike with
    /// [`Self::new`], a path whose ends are in the same place can be open.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidBezierPath`] when an invariant is not upheld, such
    /// as when a path is closed but its ends are apart.
    pub fn from_parts(
        geometry: BezierString,
        vertex_marks: Vec<VertexMarks>,
        is_closed: bool,
    ) -> Result<Self> {
        let path = Self {
            is_closed,
            geometry,
            vertex_marks: vertex_marks.into(),
        };
        path.validate()?;
        Ok(path)
    }

    /// Construct an empty path.
    pub fn empty() -> Self {
        Self {
            geometry: BezierString::empty(),
            vertex_marks: Box::default(),
            is_closed: false,
        }
    }

    /// Fit a smooth Bézier path to a line string within `allowed_error`.
    ///
    /// No vertex of the fitted path is marked. Use [`Self::set_vertex_marks`] to
    /// mark fitted segment boundaries.
    ///
    /// Unlike [`From<LineString>`], which preserves every input segment as a
    /// straight line, this method may replace several input segments with one
    /// cubic Bézier segment.
    ///
    /// # Errors
    ///
    /// Returns an error when the line string contains fewer than two
    /// coordinates or `allowed_error` is too small for fitting.
    pub fn fit_line_string(
        line_string: LineString,
        allowed_error: crate::NonNegativeF64,
    ) -> Result<Self> {
        let geometry = BezierString::from_line_string(line_string, allowed_error.get())?;
        let vertex_marks = vec![VertexMarks::NONE; geometry.num_segments() + 1];
        Self::new(geometry, vertex_marks)
    }

    /// Get the mixed straight/cubic geometry.
    pub fn geometry(&self) -> &BezierString {
        &self.geometry
    }

    /// The marks of every segment start, then those of the final segment's end.
    pub fn vertex_marks(&self) -> &[VertexMarks] {
        &self.vertex_marks
    }

    /// Return the number of segments in the path.
    pub fn num_segments(&self) -> usize {
        self.geometry.num_segments()
    }

    /// Return the number of path vertices.
    ///
    /// This is zero for an empty path and [`Self::num_segments`] plus one for
    /// every nonempty path.
    pub fn num_vertices(&self) -> usize {
        self.vertex_marks.len()
    }

    /// Set the marks of a path vertex.
    ///
    /// When the path is closed, changing either copy of the seam vertex also
    /// changes the other copy. Returns `false` for an out-of-range index.
    pub fn set_vertex_marks(&mut self, index: usize, marks: VertexMarks) -> bool {
        let Some(vertex) = self.vertex_marks.get_mut(index) else {
            return false;
        };
        *vertex = marks;

        let last = self.vertex_marks.len() - 1;
        if self.is_closed && (index == 0 || index == last) {
            self.vertex_marks[0] = marks;
            self.vertex_marks[last] = marks;
        }
        true
    }

    /// Mutably iterate over the straight and cubic segments.
    ///
    /// This permits editing endpoints and handles but not changing the segment
    /// count. Use [`Self::into_parts`] and [`Self::from_parts`] for structural
    /// edits. The ends of adjacent segments, and of a closed path, must stay
    /// together: an invalid path cannot be flattened or written.
    pub fn segments_mut(&mut self) -> std::slice::IterMut<'_, BezierSegment> {
        self.geometry.segments_mut()
    }

    /// Return whether the path has no segments.
    pub fn is_empty(&self) -> bool {
        self.geometry.is_empty()
    }

    /// Whether the path is closed, so that it has no ends. An empty path is
    /// not.
    pub fn is_closed(&self) -> bool {
        self.is_closed
    }

    /// Close a nonempty path, with a straight segment if its ends are not in
    /// the same place.
    pub fn close(&mut self) {
        if self.is_empty() || self.is_closed {
            return;
        }
        if !ends_meet(&self.geometry) {
            self.geometry.close();
            let marks = self.vertex_marks.iter().copied();
            self.vertex_marks = marks.chain([VertexMarks::NONE]).collect();
        }
        join_seam(&mut self.vertex_marks);
        self.is_closed = true;
    }

    /// As [`Self::close`], but nothing is drawn along the segment that is added.
    #[cfg(any(feature = "serde", feature = "xml"))]
    pub(crate) fn close_with_gap(&mut self) {
        if !self.is_closed
            && !ends_meet(&self.geometry)
            && let Some(end) = self.vertex_marks.last_mut()
        {
            end.gap = VirtualGap::ALL;
        }
        self.close();
    }

    /// Open a closed path. Its ends stay in the same place.
    pub fn open(&mut self) {
        self.is_closed = false;
    }

    /// Reverse the path while keeping marks attached to their vertices, and gaps
    /// to their segments.
    pub fn reverse(&mut self) {
        self.geometry.0 = self
            .geometry
            .segments()
            .rev()
            .map(|segment| match segment {
                BezierSegment::Bezier(curve) => {
                    BezierSegment::new(curve.end, Some((curve.handle2, curve.handle1)), curve.start)
                }
                BezierSegment::Line(line) => BezierSegment::new(line.end, None, line.start),
            })
            .collect();
        // The gap of a segment is on its first vertex, which was its last.
        let gaps: Vec<_> = self.vertex_marks.iter().map(|marks| marks.gap).collect();
        self.vertex_marks.reverse();
        let mut gaps = gaps.into_iter().rev().skip(1).map(VirtualGap::reversed);
        for marks in &mut self.vertex_marks {
            marks.gap = gaps.next().unwrap_or_default();
        }
        if self.is_closed {
            join_seam(&mut self.vertex_marks);
        }
    }

    /// The path with its curves replaced by straight segments, at most
    /// `allowed_error` from them. The vertices this adds are no corner or dash
    /// points, and gaps go on over them.
    ///
    /// # Errors
    ///
    /// Returns an error when the tolerance is too small or the path has become
    /// invalid after mutable segment access.
    pub fn flatten(&self, allowed_error: crate::NonNegativeF64) -> Result<Self> {
        self.validate()?;
        let (line_string, segment_ends) = self
            .geometry
            .to_line_string_with_segment_ends(allowed_error.get())?;
        let mut marks = Vec::with_capacity(line_string.0.len());
        for (end, vertex) in segment_ends.into_iter().zip(&self.vertex_marks) {
            marks.push(*vertex);
            marks.resize(end, VertexMarks::NONE.with_gap(vertex.gap));
        }
        marks.extend(self.vertex_marks.last());
        Self::from_parts(straight_segments(&line_string), marks, self.is_closed)
    }

    /// The coordinates of the path, with its curves replaced by straight
    /// segments, at most `allowed_error` from them.
    ///
    /// # Errors
    ///
    /// Returns an error when the tolerance is too small.
    pub fn to_line_string(&self, allowed_error: crate::NonNegativeF64) -> Result<LineString> {
        Ok(self.geometry.to_line_string(allowed_error.get())?)
    }

    /// Consume the path and return its geometry, the marks of its vertices and
    /// whether it is closed. See [`Self::from_parts`].
    pub fn into_parts(self) -> (BezierString, Vec<VertexMarks>, bool) {
        (self.geometry, self.vertex_marks.into_vec(), self.is_closed)
    }

    /// Iterate over segments paired with the marks of their start vertices.
    ///
    /// Those of the final segment end are the last item returned by
    /// [`Self::vertex_marks`].
    pub fn segments(&self) -> impl ExactSizeIterator<Item = (&BezierSegment, VertexMarks)> {
        self.geometry
            .segments()
            .zip(self.vertex_marks.iter().copied())
    }

    /// Validate segment continuity and the number of marks.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidBezierPath`] when an invariant is not upheld.
    pub fn validate(&self) -> Result<()> {
        let num_vertices = match self.num_segments() {
            0 => 0,
            segments => segments + 1,
        };
        let is_connected = |ends: &[BezierSegment]| ends[0].end() == ends[1].start();
        let is_seam_valid =
            || ends_meet(&self.geometry) && self.vertex_marks.first() == self.vertex_marks.last();
        if self.num_vertices() != num_vertices
            || !self.geometry.0.windows(2).all(is_connected)
            || (self.is_closed && !is_seam_valid())
        {
            return Err(Error::InvalidBezierPath);
        }
        Ok(())
    }
}

/// Checked as by [`BezierPath::from_parts`].
#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for BezierPath {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Fields {
            geometry: BezierString,
            vertex_marks: Vec<VertexMarks>,
            is_closed: bool,
        }
        let path = Fields::deserialize(deserializer)?;
        Self::from_parts(path.geometry, path.vertex_marks, path.is_closed)
            .map_err(serde::de::Error::custom)
    }
}

/// Every endpoint and Bézier handle is transformed; topology and the marks
/// of the vertices are kept.
impl Transformable for BezierPath {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.geometry.try_transform(transform)
    }
}

/// The path is closed if the ends of the line string are in the same place.
impl From<LineString> for BezierPath {
    fn from(line_string: LineString) -> Self {
        let geometry = straight_segments(&line_string);
        Self {
            is_closed: ends_meet(&geometry),
            vertex_marks: match geometry.num_segments() {
                0 => Box::default(),
                segments => vec![VertexMarks::NONE; segments + 1].into(),
            },
            geometry,
        }
    }
}

fn straight_segments(line_string: &LineString) -> BezierString {
    let segments = line_string.0.windows(2);
    BezierString::new(
        segments
            .map(|ends| BezierSegment::new(ends[0], None, ends[1]))
            .collect(),
    )
}

/// Whether a nonempty path ends where it starts.
fn ends_meet(geometry: &BezierString) -> bool {
    !geometry.is_empty() && geometry.is_closed()
}

/// Gives both ends of a closed path the marks either has, and the gap after the
/// first.
fn join_seam(marks: &mut [VertexMarks]) {
    if let [first, .., last] = marks {
        first.is_corner |= last.is_corner;
        first.is_dash_point |= last.is_dash_point;
        *last = *first;
    }
}

#[cfg(test)]
mod tests {
    use geo_types::{Coord, LineString};
    use linestring2bezier::{BezierSegment, BezierString};

    use super::{BezierPath, PointObject, VertexMarks};
    use crate::{Error, NonNegativeF64, Result, Transformable as _};

    fn assert_vertex_flag_count(path: &BezierPath) {
        let expected = if path.is_empty() {
            0
        } else {
            path.num_segments() + 1
        };
        assert_eq!(path.num_vertices(), expected);
        assert_eq!(path.vertex_marks().len(), expected);
    }

    #[test]
    fn tags_that_are_removed_are_equal_to_none() {
        let object = PointObject::new(None, geo_types::Point::new(0., 0.));
        let mut changed = object.clone();
        let _old = changed.tags.insert("key".to_owned(), String::new());
        assert_ne!(changed, object);
        changed.tags.clear();
        assert_eq!(changed, object);
    }

    #[test]
    fn bezier_path_construction_enforces_invariants() -> Result<()> {
        assert!(BezierPath::new(BezierString::empty(), Vec::new())?.is_empty());
        assert!(matches!(
            BezierPath::new(BezierString::empty(), vec![VertexMarks::NONE]),
            Err(Error::InvalidBezierPath)
        ));

        let open_geometry = BezierString::new(vec![BezierSegment::new(
            Coord { x: 0.0, y: 0.0 },
            None,
            Coord { x: 1.0, y: 0.0 },
        )]);
        assert!(matches!(
            BezierPath::new(open_geometry.clone(), vec![VertexMarks::NONE]),
            Err(Error::InvalidBezierPath)
        ));
        assert!(matches!(
            BezierPath::new(
                open_geometry.clone(),
                vec![VertexMarks::NONE, VertexMarks::NONE, VertexMarks::NONE]
            ),
            Err(Error::InvalidBezierPath)
        ));
        assert!(
            BezierPath::new(
                open_geometry,
                vec![VertexMarks::NONE, VertexMarks::CORNER_AND_DASH_POINT]
            )
            .is_ok()
        );

        let closed_geometry = BezierString::new(vec![
            BezierSegment::new(Coord { x: 0.0, y: 0.0 }, None, Coord { x: 1.0, y: 0.0 }),
            BezierSegment::new(Coord { x: 1.0, y: 0.0 }, None, Coord { x: 0.0, y: 0.0 }),
        ]);
        assert!(matches!(
            BezierPath::new(
                closed_geometry.clone(),
                vec![
                    VertexMarks::NONE,
                    VertexMarks::NONE,
                    VertexMarks::CORNER_AND_DASH_POINT
                ]
            ),
            Err(Error::InvalidBezierPath)
        ));
        assert!(
            BezierPath::new(
                closed_geometry,
                vec![
                    VertexMarks::CORNER_AND_DASH_POINT,
                    VertexMarks::NONE,
                    VertexMarks::CORNER_AND_DASH_POINT
                ]
            )
            .is_ok()
        );
        Ok(())
    }

    /// Also one that is open though it ends where it started.
    #[test]
    fn a_path_taken_apart_can_be_put_together_again() -> Result<()> {
        let ring = LineString::from(vec![(0., 0.), (1., 0.), (0., 0.)]);
        let closed = BezierPath::from(ring);
        let mut open = closed.clone();
        open.open();
        assert!(open.set_vertex_marks(0, VertexMarks::CORNER_AND_DASH_POINT));

        for path in [closed, open] {
            let (geometry, flags, is_closed) = path.clone().into_parts();
            assert_eq!(BezierPath::from_parts(geometry, flags, is_closed)?, path);
        }
        let apart = LineString::from(vec![(0., 0.), (1., 0.)]);
        let (geometry, flags, _) = BezierPath::from(apart).into_parts();
        assert!(BezierPath::from_parts(geometry, flags, true).is_err());
        Ok(())
    }

    #[test]
    fn flattening_replaces_curves_and_keeps_marks_and_openness() -> Result<()> {
        let corner = |x, y| Coord { x, y };
        let handles = Some((corner(0., 1.), corner(1., 1.)));
        let geometry = BezierString::new(vec![
            BezierSegment::new(corner(0., 0.), handles, corner(1., 0.)),
            BezierSegment::new(corner(1., 0.), None, corner(0., 0.)),
        ]);
        let marks = vec![
            VertexMarks::CORNER,
            VertexMarks::CORNER_AND_DASH_POINT,
            VertexMarks::NONE,
        ];
        let path = BezierPath::from_parts(geometry, marks, false)?;

        let flat = path.flatten(NonNegativeF64::clamped_from(0.05))?;
        assert!(!flat.is_closed());
        assert!(flat.num_segments() > 2);
        assert!(
            flat.segments()
                .all(|(segment, _)| !segment.is_bezier_curve())
        );
        assert_eq!(
            flat.geometry().to_line_string(1.)?,
            path.to_line_string(NonNegativeF64::clamped_from(0.05))?
        );
        let marked: Vec<_> = flat
            .segments()
            .filter(|(_, marks)| marks.is_marked())
            .map(|(segment, marks)| (segment.start(), marks))
            .collect();
        assert_eq!(
            marked,
            [
                (corner(0., 0.), VertexMarks::CORNER),
                (corner(1., 0.), VertexMarks::CORNER_AND_DASH_POINT)
            ]
        );
        assert!(
            BezierPath::empty()
                .flatten(NonNegativeF64::one())?
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn try_transform_preserves_bezier_structure_and_flags() -> Result<()> {
        let geometry = BezierString::new(vec![BezierSegment::new(
            Coord { x: 0.0, y: 0.0 },
            Some((Coord { x: 0.0, y: 1.0 }, Coord { x: 1.0, y: 1.0 })),
            Coord { x: 1.0, y: 0.0 },
        )]);
        let mut path = BezierPath::new(
            geometry,
            vec![VertexMarks::CORNER_AND_DASH_POINT, VertexMarks::NONE],
        )?;

        path.try_transform(|coord| {
            Ok::<_, Error>(Coord {
                x: coord.x + 2.0,
                y: coord.y - 3.0,
            })
        })?;

        assert_eq!(
            path.vertex_marks(),
            [VertexMarks::CORNER_AND_DASH_POINT, VertexMarks::NONE]
        );
        assert_vertex_flag_count(&path);
        let Some(BezierSegment::Bezier(curve)) = path.geometry().segments().next() else {
            return Err(Error::InvalidBezierPath);
        };
        assert_eq!(curve.start, Coord { x: 2.0, y: -3.0 });
        assert_eq!(curve.handle1, Coord { x: 2.0, y: -2.0 });
        assert_eq!(curve.handle2, Coord { x: 3.0, y: -2.0 });
        assert_eq!(curve.end, Coord { x: 3.0, y: -3.0 });
        Ok(())
    }

    #[test]
    fn fitting_line_string_creates_curves_with_one_flag_per_vertex() -> Result<()> {
        let path = BezierPath::fit_line_string(
            LineString::from(vec![
                (0.0, 0.0),
                (1.0, 1.0),
                (2.0, 0.0),
                (3.0, -1.0),
                (4.0, 0.0),
            ]),
            NonNegativeF64::clamped_from(0.1),
        )?;

        assert!(
            path.geometry()
                .segments()
                .any(BezierSegment::is_bezier_curve)
        );
        assert_vertex_flag_count(&path);
        assert!(path.vertex_marks().iter().all(|marks| !marks.is_marked()));
        Ok(())
    }

    #[test]
    fn reversing_keeps_flags_on_their_vertices() -> Result<()> {
        let mut path = BezierPath::new(
            BezierString::new(vec![
                BezierSegment::new(Coord { x: 0.0, y: 0.0 }, None, Coord { x: 1.0, y: 0.0 }),
                BezierSegment::new(Coord { x: 1.0, y: 0.0 }, None, Coord { x: 2.0, y: 0.0 }),
            ]),
            vec![
                VertexMarks::CORNER,
                VertexMarks::NONE,
                VertexMarks::DASH_POINT,
            ],
        )?;
        path.reverse();
        assert_eq!(
            path.vertex_marks(),
            [
                VertexMarks::DASH_POINT,
                VertexMarks::NONE,
                VertexMarks::CORNER
            ]
        );
        assert_vertex_flag_count(&path);
        assert_eq!(
            path.geometry().segments().next().map(BezierSegment::start),
            Some(Coord { x: 2.0, y: 0.0 })
        );
        Ok(())
    }
}
