//! Area objects.

use geo_types::Coord;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::{Reader, Writer};

use super::{
    FileCoord, add_file_coords, parse_file_coords, parse_tags, paths_from_file_coords,
    write_file_coords, write_tags,
};
use crate::objects::{AreaObject, BezierPolygon, ObjectMetadata, PatternRotation};
use crate::symbols::{AreaPathSymbolId, SymbolSet};
use crate::xml::attrs::try_get_attr_raw;
use crate::xml::units::{from_file_coords, to_file_coords};
use crate::xml::{Error, Result, Section};

impl PatternRotation {
    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        writer.write_event(Event::Start(
            BytesStart::new("pattern")
                .with_attributes([("rotation", self.rotation.to_string().as_str())]),
        ))?;
        let coord = to_file_coords(self.coord)?;
        writer.write_event(Event::Empty(BytesStart::new("coord").with_attributes([
            ("x", coord.x.to_string().as_str()),
            ("y", coord.y.to_string().as_str()),
        ])))?;
        writer.write_event(Event::End(BytesEnd::new("pattern")))?;
        Ok(())
    }
}

impl AreaObject {
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_set: &SymbolSet,
    ) -> Result<()> {
        let index = symbol_set.file_index(self.symbol);

        self.write_content(writer, Some(index))
    }

    /// Write a full object element for use inside a point symbol.
    pub(in crate::xml) fn write_as_element<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
    ) -> Result<()> {
        self.write_content(writer, None)
    }

    fn write_content<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_index: Option<i32>,
    ) -> Result<()> {
        let mut start = BytesStart::new("object").with_attributes([("type", "1")]);
        if let Some(symbol_index) = symbol_index {
            start.push_attribute(("symbol", symbol_index.to_string().as_str()));
        }
        writer.write_event(Event::Start(start))?;

        write_tags(writer, &self.metadata.tags)?;

        let mut coords = Vec::new();
        for ring in self.geometry.rings() {
            add_file_coords(ring, &mut coords)?;
        }
        write_file_coords(writer, &coords)?;
        self.pattern_rotation.write(writer)?;
        writer.write_event(Event::End(BytesEnd::new("object")))?;
        Ok(())
    }

    /// Parse an area object through its closing `object` element.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        symbol: Option<AreaPathSymbolId>,
    ) -> Result<Self> {
        let mut metadata = ObjectMetadata::default();
        let mut pattern_rotation = PatternRotation::default();
        let mut file_coords = Vec::new();
        let mut buf = Vec::new();

        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(start) => match start.local_name().as_ref() {
                    "coords" => {
                        let count = try_get_attr_raw(&start, "count")
                            .ok()
                            .flatten()
                            .unwrap_or(0);
                        file_coords.reserve(count);
                    }
                    "tags" => parse_tags(reader, &mut metadata)?,
                    "pattern" => {
                        pattern_rotation.rotation = try_get_attr_raw(&start, "rotation")
                            .ok()
                            .flatten()
                            .unwrap_or(pattern_rotation.rotation);
                    }
                    "coord" => {
                        let x = try_get_attr_raw(&start, "x")?.unwrap_or(0);
                        let y = try_get_attr_raw(&start, "y")?.unwrap_or(0);
                        pattern_rotation.coord = from_file_coords(Coord { x, y });
                    }
                    _ => (),
                },
                Event::End(end) if end.local_name().as_ref() == "object" => break,
                Event::Text(text) => parse_file_coords(text.as_ref(), &mut file_coords)?,
                Event::Eof => return Err(Error::UnexpectedEof(Section::AreaObject)),
                _ => (),
            }
        }

        Ok(Self {
            metadata,
            pattern_rotation,
            symbol,
            geometry: bezier_polygon_from_file_coords(&file_coords)
                .unwrap_or_else(BezierPolygon::empty),
        })
    }
}

fn bezier_polygon_from_file_coords(coords: &[FileCoord]) -> Option<BezierPolygon> {
    let mut rings = paths_from_file_coords(coords).into_iter();
    Some(BezierPolygon {
        exterior: rings.next()?,
        interiors: rings.collect(),
    })
}

#[cfg(test)]
mod tests {

    use quick_xml::{Reader, Writer, events::Event};

    use super::AreaObject;
    use crate::{NonNegativeF64, objects::VertexMarks};

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn parsed_polygon_owns_closed_bezier_rings_and_dash_points() -> TestResult {
        let mut reader = Reader::from_str(
            r#"<object><coords count="7">0 0 32;2000 0;1000 1000 2;500 250 32;1000 250;750 750;500 250 50;</coords><pattern rotation="0"></pattern></object>"#,
        );
        assert!(matches!(reader.read_event()?, Event::Start(_)));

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
                VertexMarks::BOTH,
                VertexMarks::NONE,
                VertexMarks::NONE,
                VertexMarks::BOTH
            ]
        );

        let mut writer = Writer::new(Vec::new());
        area.write_content(&mut writer, None)?;
        let output = String::from_utf8(writer.into_inner())?;
        assert!(output.contains("0 0 32;2000 0;1000 1000;0 0 50;"));
        assert!(output.contains("500 250 32;1000 250;750 750;500 250 50;"));
        Ok(())
    }

    #[test]
    fn an_open_ring_is_written_open_but_filled_closed() -> TestResult {
        let mut reader = Reader::from_str(
            r#"<object><coords count="6">0 0;2000 0;1000 1000 16;5 5;7 5;5 5 16;</coords></object>"#,
        );
        assert!(matches!(reader.read_event()?, Event::Start(_)));
        let mut area = AreaObject::parse(&mut reader, None)?;
        assert!(area.geometry.rings().all(|ring| !ring.is_closed()));

        let filled = area.geometry.to_polygon(NonNegativeF64::one())?;
        assert_eq!(filled.exterior().0.len(), 4);
        assert!(filled.exterior().is_closed() && filled.interiors()[0].is_closed());

        area.geometry = area.geometry.flatten(NonNegativeF64::one())?;
        let mut writer = Writer::new(Vec::new());
        area.write_content(&mut writer, None)?;
        let output = String::from_utf8(writer.into_inner())?;
        assert!(
            output.contains(">0 0;2000 0;1000 1000 16;5 5;7 5;5 5 16;<"),
            "{output}"
        );
        Ok(())
    }
}
