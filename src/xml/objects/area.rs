//! Area objects.

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use super::{parse_path_object, write_path_object};
use crate::objects::{AreaObject, BezierPolygon, PatternRotation};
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
            self.geometry.rings(),
            Some(&self.pattern_rotation),
        )
    }

    /// Parse an area object through its closing `object` element.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        symbol: Option<AreaPathSymbolId>,
    ) -> Result<Self> {
        let (tags, paths, pattern_rotation) = parse_path_object(reader)?;
        let mut rings = paths.into_iter();
        let geometry = rings
            .next()
            .map_or_else(BezierPolygon::empty, |exterior| BezierPolygon {
                exterior,
                interiors: rings.collect(),
            });
        Ok(Self {
            tags,
            pattern_rotation,
            symbol,
            geometry,
        })
    }
}

#[cfg(test)]
mod tests {

    use quick_xml::Writer;

    use super::AreaObject;
    use crate::{NonNegativeF64, objects::VertexMarks, xml::reader::XmlReader};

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
    fn an_open_ring_is_written_open_but_filled_closed() -> TestResult {
        let (mut reader, _) = XmlReader::open(r#"<object><coords count="6">0 0;2000 0;1000 1000 16;5 5;7 5;5 5 16;</coords></object>"#.as_bytes())?;
        let mut area = AreaObject::parse(&mut reader, None)?;
        assert!(area.geometry.rings().all(|ring| !ring.is_closed()));

        let filled = area.geometry.to_polygon(NonNegativeF64::one())?;
        assert_eq!(filled.exterior().0.len(), 4);
        assert!(filled.exterior().is_closed() && filled.interiors()[0].is_closed());

        area.geometry = area.geometry.flatten(NonNegativeF64::one())?;
        let mut writer = Writer::new(Vec::new());
        area.write(&mut writer, None)?;
        let output = String::from_utf8(writer.into_inner())?;
        assert!(
            output.contains(">0 0;2000 0;1000 1000 16;5 5;7 5;5 5 16;<"),
            "{output}"
        );
        Ok(())
    }
}
