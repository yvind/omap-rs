//! Area objects.

use std::borrow::Cow;

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use super::{parse_path_object, write_path_object};
use crate::objects::{
    AreaObject, BezierPath, BezierPolygon, BezierSegment, BezierString, PatternRotation,
    VertexMarks, VirtualGap,
};
use crate::symbols::AreaPathSymbolId;
use crate::xml::Result;
use crate::xml::reader::{XmlReader, attr_or, coord};
use crate::xml::tag::Tag;
use crate::xml::units::to_file_coords;

impl PatternRotation {
    /// Reads `element` if it is a `<pattern>`, or the `<coord>` in one.
    pub(super) fn parse(&mut self, name: &str, element: &BytesStart<'_>) -> Result<()> {
        match name {
            "pattern" => self.rotation = attr_or(element, "rotation", self.rotation),
            "coord" => self.coord = coord(element, "x", "y")?,
            _ => (),
        }
        Ok(())
    }

    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        let position = to_file_coords(self.coord)?;
        Tag::new("pattern")
            .attr("rotation", self.rotation)
            .content(writer, |writer| {
                Tag::new("coord")
                    .attr("x", position.x)
                    .attr("y", position.y)
                    .empty(writer)
            })
    }
}

/// The rings of `polygon` as Mapper has them. It has no gaps, but a ring there can be
/// open, which looks the same as one with a gap along a straight segment.
pub(in crate::xml) fn file_rings(polygon: &BezierPolygon) -> Vec<Cow<'_, BezierPath>> {
    let rings = polygon.rings();
    rings
        .map(|ring| opened_at_gap(ring).map_or(Cow::Borrowed(ring), Cow::Owned))
        .collect()
}

/// `ring` without the segment that is its only gap, if it has one and it is straight.
fn opened_at_gap(ring: &BezierPath) -> Option<BezierPath> {
    let is_gap = |(_, marks): &(&BezierSegment, VertexMarks)| marks.gap != VirtualGap::NONE;
    let gap = ring.segments().position(|segment| is_gap(&segment))?;
    let (segment, marks) = ring.segments().nth(gap)?;
    let is_only_gap = !ring
        .segments()
        .skip(gap + 1)
        .any(|segment| is_gap(&segment));
    if !ring.is_closed()
        || ring.num_segments() < 2
        || !is_only_gap
        || marks.gap != VirtualGap::ALL
        || segment.is_bezier_curve()
    {
        return None;
    }
    // The ring now starts after the gap, and ends before it.
    let (BezierString(mut segments), mut marks, _) = ring.clone().into_parts();
    segments.rotate_left(gap + 1);
    let _gap = segments.pop();
    // The last vertex is the first again.
    let _seam = marks.pop();
    marks[gap].gap = VirtualGap::NONE;
    let count = marks.len();
    marks.rotate_left((gap + 1) % count);
    BezierPath::from_parts(BezierString::new(segments), marks, false).ok()
}

impl AreaObject {
    /// Writes the object. Only one in the map names its `symbol`.
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol: Option<i32>,
    ) -> Result<()> {
        write_path_object(
            writer,
            symbol,
            &self.tags,
            file_rings(&self.geometry).iter().map(Cow::as_ref),
            Some(&self.pattern_rotation),
        )
    }

    /// Parse an area object through its closing `object` element.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        symbol: Option<AreaPathSymbolId>,
    ) -> Result<Self> {
        let (tags, paths, pattern_rotation) = parse_path_object(reader)?;
        Ok(Self {
            tags,
            pattern_rotation,
            symbol,
            geometry: BezierPolygon::from_rings(paths),
        })
    }
}

#[cfg(test)]
mod tests {

    use quick_xml::Writer;

    use super::AreaObject;
    use crate::{
        objects::{VertexMarks, VirtualGap},
        xml::reader::XmlReader,
    };

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn parsed_polygon_owns_closed_bezier_rings_and_dash_points() -> TestResult {
        let (mut reader, _) = XmlReader::open(r#"<object><coords count="7">0 0 32;2000 0;1000 1000 2;500 250 32;1000 250;750 750;500 250 50;</coords><pattern rotation="0"></pattern></object>"#.as_bytes())?;

        let area = AreaObject::parse(&mut reader, None)?;
        assert!(area.geometry.exterior().is_closed());
        assert_eq!(area.geometry.interiors().len(), 1);
        assert!(area.geometry.interiors()[0].is_closed());
        for ring in std::iter::once(area.geometry.exterior()).chain(area.geometry.interiors()) {
            assert_eq!(ring.num_vertices(), ring.num_segments() + 1);
        }
        assert_eq!(
            area.geometry.exterior().vertex_marks(),
            [
                VertexMarks::CORNER_AND_DASH_POINT,
                VertexMarks::NONE,
                VertexMarks::NONE,
                VertexMarks::CORNER_AND_DASH_POINT
            ]
        );

        let mut writer = Writer::new(Vec::new());
        area.write(&mut writer, None)?;
        let output = String::from_utf8(writer.into_inner())?;
        assert!(output.contains("0 0 32;2000 0;1000 1000;0 0 50;"));
        assert!(output.contains("500 250 32;1000 250;750 750;500 250 50;"));
        Ok(())
    }

    #[test]
    fn an_open_ring_is_closed_with_a_gap_and_written_open() -> TestResult {
        let (mut reader, _) = XmlReader::open(r#"<object><coords count="6">0 0;2000 0;1000 1000 48;5 5;7 5;6 6 16;</coords></object>"#.as_bytes())?;
        let mut area = AreaObject::parse(&mut reader, None)?;
        area.geometry.validate()?;
        for ring in area.geometry.rings() {
            let gaps: Vec<_> = ring.segments().map(|(_, marks)| marks.gap).collect();
            assert_eq!(gaps, [VirtualGap::NONE, VirtualGap::NONE, VirtualGap::ALL]);
        }

        let written = |area: &AreaObject| -> TestResult<String> {
            let mut writer = Writer::new(Vec::new());
            area.write(&mut writer, None)?;
            Ok(String::from_utf8(writer.into_inner())?)
        };
        let output = written(&area)?;
        let coords = ">0 0;2000 0;1000 1000 48;5 5;7 5;6 6 16;<";
        assert!(output.contains(coords), "{output}");
        // The gap is not last then.
        area.reverse();
        let output = written(&area)?;
        let coords = ">1000 1000 32;2000 0;0 0 16;6 6;7 5;5 5 16;<";
        assert!(output.contains(coords), "{output}");
        Ok(())
    }
}
