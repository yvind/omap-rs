//! Map objects: their coordinates, flags and tags.

mod area;
mod line;
mod map_object;
mod point;
mod rectangle;
mod text;

use geo_types::Coord;
use quick_xml::Writer;

use crate::objects::{
    BezierPath, BezierSegment, BezierString, MapObject, PatternRotation, Tags, VertexMarks,
};
use crate::xml::reader::{XmlReader, attr};
use crate::xml::tag::Tag;
use crate::xml::units::{from_file_coords, to_file_coords};
use crate::xml::{CoordinateComponent, Error, Result};

type FileCoord = (Coord<i32>, u8);

/// A coordinate starts a cubic Bézier segment.
const COORD_FLAG_CURVE_START: u8 = 1;

/// A coordinate ends a path that is closed.
const COORD_FLAG_CLOSE_POINT: u8 = 2;

/// A coordinate ends a path. Files often leave it out for the last path.
const COORD_FLAG_HOLE_POINT: u8 = 16;

/// A coordinate is a dash point.
const COORD_FLAG_DASH_POINT: u8 = 32;

/// The marks of a coordinate with `flags`: Mapper's dash point is both.
fn marks(flags: u8) -> VertexMarks {
    if flags & COORD_FLAG_DASH_POINT != 0 {
        VertexMarks::CORNER_AND_DASH_POINT
    } else {
        VertexMarks::NONE
    }
}

/// The flag of a coordinate with `marks`: a dash point if it has either.
fn dash_flag(marks: VertexMarks) -> u8 {
    if marks.is_marked() {
        COORD_FLAG_DASH_POINT
    } else {
        0
    }
}

const COORD_FLAGS_PATH_END: u8 = COORD_FLAG_CLOSE_POINT | COORD_FLAG_HOLE_POINT;

/// Whether `object` has no geometry, so is not written.
pub(in crate::xml) fn geometry_is_empty(object: &MapObject) -> bool {
    match object {
        MapObject::Line(object) => object.geometry.is_empty(),
        MapObject::Area(object) => object.geometry.is_empty(),
        MapObject::Text(object) => object.geometry.is_empty(),
        MapObject::Point(_) | MapObject::Rectangle(_) => false,
    }
}

/// The paths of a line or area object in the file. Paths of a single point are
/// left out.
fn paths_from_file_coords(coords: &[FileCoord]) -> Vec<BezierPath> {
    coords
        .split_inclusive(|(_, flags)| flags & COORD_FLAGS_PATH_END != 0)
        .filter_map(bezier_from_file_coords)
        .filter(|path| !path.is_empty())
        .collect()
}

/// Build the exact mixed line/Bézier representation encoded by Mapper's raw
/// coordinate flags.
///
/// A coordinate with bit 0 set starts a cubic Bézier whose two handles and end
/// point are the following three coordinates. An end point may also start the
/// next curve, so it is deliberately visited again in that case.
fn bezier_from_file_coords(coords: &[FileCoord]) -> Option<BezierPath> {
    let mut segments = Vec::new();
    let mut vertex_marks = coords
        .first()
        .map(|&(_, flags)| marks(flags))
        .into_iter()
        .collect::<Vec<_>>();
    let mut previous_anchor = None;
    let mut index = 0;

    while index < coords.len() {
        let (file_coord, flag) = coords[index];
        let coord = from_file_coords(file_coord);

        if let Some((previous_index, previous_coord)) = previous_anchor
            && previous_index != index
        {
            segments.push(BezierSegment::new(previous_coord, None, coord));
            vertex_marks.push(marks(flag));
        }

        if flag & COORD_FLAG_CURVE_START != 0 && index + 3 < coords.len() {
            let handle1 = from_file_coords(coords[index + 1].0);
            let handle2 = from_file_coords(coords[index + 2].0);
            let end_index = index + 3;
            let end = from_file_coords(coords[end_index].0);
            segments.push(BezierSegment::new(coord, Some((handle1, handle2)), end));
            vertex_marks.push(marks(coords[end_index].1));
            previous_anchor = Some((end_index, end));

            if coords[end_index].1 & COORD_FLAG_CURVE_START != 0 {
                index = end_index;
            } else {
                index = end_index + 1;
            }
        } else {
            previous_anchor = Some((index, coord));
            index += 1;
        }
    }

    let mut path = BezierPath {
        geometry: BezierString::new(segments),
        vertex_marks: vertex_marks.into(),
        is_closed: false,
    };
    path.validate().ok()?;
    let end_flags = coords.last().map_or(0, |(_, flags)| *flags);
    if end_flags & COORD_FLAG_CLOSE_POINT != 0 {
        path.close();
    }
    Some(path)
}

/// Adds `path` to the coordinates of an object, unless it is empty.
fn add_file_coords(path: &BezierPath, coords: &mut Vec<FileCoord>) -> Result<()> {
    path.validate()?;
    if path.is_empty() {
        return Ok(());
    }
    let final_vertex = path
        .geometry
        .segments()
        .last()
        .map(BezierSegment::end)
        .ok_or(Error::ObjectError)?;

    coords.reserve(path.geometry.num_points());
    for (index, segment) in path.geometry.segments().enumerate() {
        let dash_flag = dash_flag(path.vertex_marks[index]);
        match segment {
            BezierSegment::Bezier(curve) => {
                coords.push((
                    to_file_coords(curve.start)?,
                    COORD_FLAG_CURVE_START | dash_flag,
                ));
                coords.push((to_file_coords(curve.handle1)?, 0));
                coords.push((to_file_coords(curve.handle2)?, 0));
            }
            BezierSegment::Line(line) => {
                coords.push((to_file_coords(line.start)?, dash_flag));
            }
        }
    }
    let final_dash_flag = dash_flag(path.vertex_marks.last().copied().unwrap_or_default());
    let close_flag = if path.is_closed {
        COORD_FLAG_CLOSE_POINT
    } else {
        0
    };
    coords.push((
        to_file_coords(final_vertex)?,
        COORD_FLAG_HOLE_POINT | close_flag | final_dash_flag,
    ));
    Ok(())
}

fn parse_file_coords(text: &str, coords: &mut Vec<FileCoord>) -> Result<()> {
    for vertex in text.split_terminator(';') {
        let mut parts = vertex.split_whitespace();
        let x = parts
            .next()
            .ok_or(Error::MissingCoordinateComponent(CoordinateComponent::X))?
            .parse()?;
        let y = parts
            .next()
            .ok_or(Error::MissingCoordinateComponent(CoordinateComponent::Y))?
            .parse()?;
        let flags = parts.next().map(str::parse).transpose()?.unwrap_or(0);
        coords.push((Coord { x, y }, flags));
    }
    Ok(())
}

/// Reads what a line or an area has: its coordinates and how its pattern is
/// turned.
fn parse_path_object<R: std::io::BufRead>(
    reader: &mut XmlReader<R>,
) -> Result<(Tags, Vec<BezierPath>, PatternRotation)> {
    let mut tags = Tags::default();
    let mut coords = Vec::new();
    let mut pattern_rotation = PatternRotation::default();
    reader.children("object", |reader, name, element| {
        match name {
            "tags" => parse_tags(reader, &mut tags)?,
            "coords" => parse_file_coords(&reader.text()?, &mut coords)?,
            _ => pattern_rotation.parse(name, element)?,
        }
        Ok(())
    })?;
    Ok((tags, paths_from_file_coords(&coords), pattern_rotation))
}

/// Reads the tags of an object into `tags`.
fn parse_tags<R: std::io::BufRead>(reader: &mut XmlReader<R>, tags: &mut Tags) -> Result<()> {
    reader.children("tags", |reader, name, element| {
        if name == "t" {
            let key = attr(element, "k")?.unwrap_or_default();
            let _old_value = tags.insert(key, reader.text()?);
        }
        Ok(())
    })
}

fn write_tags<W: std::io::Write>(writer: &mut Writer<W>, tags: &Tags) -> Result<()> {
    if tags.is_empty() {
        return Ok(());
    }
    Tag::new("tags").content(writer, |writer| {
        for (key, value) in tags.iter() {
            Tag::new("t").attr("k", key).text(writer, value)?;
        }
        Ok(())
    })
}

/// Writes a line or an area. Only an object in the map names its `symbol`.
fn write_path_object<'a, W: std::io::Write>(
    writer: &mut Writer<W>,
    symbol: Option<i32>,
    tags: &Tags,
    paths: impl IntoIterator<Item = &'a BezierPath>,
    pattern_rotation: Option<&PatternRotation>,
) -> Result<()> {
    let mut coords = Vec::new();
    for path in paths {
        add_file_coords(path, &mut coords)?;
    }
    Tag::new("object")
        .attr("type", 1)
        .optional("symbol", symbol)
        .content(writer, |writer| {
            write_tags(writer, tags)?;
            write_file_coords(writer, &coords)?;
            pattern_rotation.map_or(Ok(()), |pattern| pattern.write(writer))
        })
}

/// Write file coordinates as the content of a `<coords>` element.
fn write_file_coords<W: std::io::Write>(
    writer: &mut Writer<W>,
    coords: &[FileCoord],
) -> Result<()> {
    let mut content = String::new();
    for (coord, flag) in coords {
        content.push_str(&coord.x.to_string());
        content.push(' ');
        content.push_str(&coord.y.to_string());
        if *flag != 0 {
            content.push(' ');
            content.push_str(&flag.to_string());
        }
        content.push(';');
    }
    Tag::new("coords")
        .attr("count", coords.len())
        .text(writer, &content)
}

#[cfg(test)]
mod tests {
    use geo_types::Coord;

    use super::{
        COORD_FLAG_CURVE_START, COORD_FLAG_DASH_POINT, COORD_FLAG_HOLE_POINT, add_file_coords,
        bezier_from_file_coords,
    };
    use crate::NonNegativeF64;
    use crate::objects::{BezierPath, BezierSegment, BezierString, VertexMarks};

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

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
    fn dash_flags_align_with_segment_start_vertices_and_final_end() {
        let path = bezier_from_file_coords(&[
            (Coord { x: 0, y: 0 }, COORD_FLAG_DASH_POINT),
            (Coord { x: 1_000, y: 0 }, 33),
            (Coord { x: 1_000, y: 1_000 }, 0),
            (Coord { x: 2_000, y: 1_000 }, 0),
            (Coord { x: 2_000, y: 0 }, 32),
            (Coord { x: 3_000, y: 0 }, 0),
        ]);
        assert!(path.is_some());
        let Some(path) = path else {
            return;
        };

        assert_eq!(path.geometry().num_segments(), 3);
        assert_eq!(
            path.vertex_marks(),
            [
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::NONE
            ]
        );
        assert_vertex_flag_count(&path);
        assert!(matches!(path.geometry().0[0], BezierSegment::Line(_)));
        assert!(matches!(path.geometry().0[1], BezierSegment::Bezier(_)));
        assert!(matches!(path.geometry().0[2], BezierSegment::Line(_)));
        assert_eq!(
            path.segments().map(|(_, marks)| marks).collect::<Vec<_>>(),
            [
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::CORNER_AND_DASH_POINT
            ]
        );
    }

    #[test]
    fn closed_path_combines_first_and_closing_vertex_dash_flags() {
        let path = bezier_from_file_coords(&[
            (Coord { x: 0, y: 0 }, 32),
            (Coord { x: 1_000, y: 0 }, 0),
            (Coord { x: 0, y: 0 }, 2),
        ]);
        assert!(path.is_some());
        let Some(path) = path else {
            return;
        };

        assert_eq!(path.geometry().num_segments(), 2);
        assert_eq!(
            path.vertex_marks(),
            [
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::NONE,
                VertexMarks::CORNER_AND_DASH_POINT
            ]
        );
        assert_vertex_flag_count(&path);
    }

    #[test]
    fn paths_that_differ_are_not_equal() {
        let read = |coords: &[(i32, i32, u8)]| {
            let coords: Vec<_> = coords
                .iter()
                .map(|&(x, y, flags)| (Coord { x, y }, flags))
                .collect();
            bezier_from_file_coords(&coords).expect("is a path")
        };
        let curve = [(0, 0, 1), (0, 1, 0), (1, 1, 0), (1, 0, 0)];
        let with = |index: usize, coord| {
            let mut changed = curve;
            changed[index] = coord;
            read(&changed)
        };

        assert_eq!(read(&curve), read(&curve));
        assert_ne!(read(&curve), with(0, (0, 0, 0)), "lines, not a curve");
        assert_ne!(read(&curve), with(1, (0, 2, 0)), "another handle");
        assert_ne!(read(&curve), with(3, (1, 0, 32)), "a dash point");
        assert_ne!(read(&curve), read(&curve[..2]), "shorter");
    }

    #[test]
    fn the_end_of_every_path_is_marked() -> TestResult {
        let read = |flags| {
            bezier_from_file_coords(&[(Coord { x: 0, y: 0 }, 0), (Coord { x: 9, y: 9 }, flags)])
                .expect("is a path")
        };
        let mut coords = Vec::new();
        for flags in [0, 1, 16] {
            assert_eq!(read(flags), read(0), "the paths are the same");
            add_file_coords(&read(flags), &mut coords)?;
        }
        let flags: Vec<_> = coords.iter().map(|(_, flags)| *flags).collect();
        assert_eq!(flags, [0, 16, 0, 16, 0, 16]);
        Ok(())
    }

    #[test]
    fn a_path_ending_where_it_started_is_closed_only_if_marked_so() {
        let read = |end_flags| {
            bezier_from_file_coords(&[
                (Coord { x: 0, y: 0 }, 0),
                (Coord { x: 1_000, y: 0 }, 0),
                (Coord { x: 0, y: 0 }, end_flags),
            ])
            .expect("is a path")
        };
        assert!(read(2).is_closed());
        assert!(read(18).is_closed());

        let mut open = read(16);
        assert!(!open.is_closed());
        assert_ne!(open, read(2));
        assert_eq!(open.flatten(NonNegativeF64::one()).expect("flattens"), open);
        open.close();
        assert_eq!(open, read(2), "closing adds no segment");
        open.open();
        assert_eq!(open, read(0));
    }

    #[test]
    fn open_path_preserves_both_endpoint_dash_flags() {
        let path = bezier_from_file_coords(&[
            (Coord { x: 0, y: 0 }, COORD_FLAG_DASH_POINT),
            (Coord { x: 1_000, y: 0 }, COORD_FLAG_DASH_POINT),
            (Coord { x: 2_000, y: 0 }, COORD_FLAG_DASH_POINT),
            (Coord { x: 3_000, y: 0 }, COORD_FLAG_DASH_POINT),
        ]);
        assert!(path.is_some());
        let Some(path) = path else {
            return;
        };

        assert_eq!(path.geometry().num_segments(), 3);
        assert_eq!(
            path.vertex_marks(),
            [
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::CORNER_AND_DASH_POINT
            ]
        );
        assert_vertex_flag_count(&path);
    }

    #[test]
    fn both_ends_of_a_curve_keep_their_dash_points() -> TestResult {
        let path = BezierPath::new(
            BezierString::new(vec![BezierSegment::new(
                Coord { x: 0.0, y: 0.0 },
                Some((Coord { x: 0.0, y: 1.0 }, Coord { x: 1.0, y: 1.0 })),
                Coord { x: 1.0, y: 0.0 },
            )]),
            vec![
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::CORNER_AND_DASH_POINT,
            ],
        )?;

        let mut coords = Vec::new();
        add_file_coords(&path, &mut coords)?;
        assert_eq!(coords[0].1, COORD_FLAG_CURVE_START | COORD_FLAG_DASH_POINT);
        assert_eq!(
            coords.last().map(|coord| coord.1),
            Some(COORD_FLAG_HOLE_POINT | COORD_FLAG_DASH_POINT)
        );
        Ok(())
    }
}
