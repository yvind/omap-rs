//! Line objects.

use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::{Reader, Writer};

use super::{
    add_file_coords, parse_file_coords, parse_tags, paths_from_file_coords, write_file_coords,
    write_tags,
};
use crate::objects::{BezierPath, LineObject, ObjectMetadata, PatternRotation};
use crate::symbols::{LinePathSymbolId, SymbolSet};
use crate::xml::attrs::try_get_attr_raw;
use crate::xml::{Error, Result, Section};

impl LineObject {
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

    pub(super) fn write_content<W: std::io::Write>(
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
        add_file_coords(&self.geometry, &mut coords)?;
        write_file_coords(writer, &coords)?;
        // Mapper writes one for lines too, where it has no effect.
        PatternRotation::default().write(writer)?;
        writer.write_event(Event::End(BytesEnd::new("object")))?;
        Ok(())
    }

    /// Parse a line object through its closing `object` element.
    ///
    /// Mapper can make a line of several paths out of an area with holes. It becomes
    /// a line for each. One without any path becomes an empty line.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        symbol: Option<LinePathSymbolId>,
    ) -> Result<Vec<Self>> {
        let mut metadata = ObjectMetadata::default();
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
                    _ => (),
                },
                Event::End(end) if end.local_name().as_ref() == "object" => break,
                Event::Text(text) => parse_file_coords(text.as_ref(), &mut file_coords)?,
                Event::Eof => return Err(Error::UnexpectedEof(Section::LineObject)),
                _ => (),
            }
        }

        let mut paths = paths_from_file_coords(&file_coords);
        if paths.is_empty() {
            paths.push(BezierPath::empty());
        }
        let metadata = std::iter::repeat_n(metadata, paths.len());
        let lines = metadata.zip(paths).map(|(metadata, geometry)| Self {
            metadata,
            symbol,
            geometry,
        });
        Ok(lines.collect())
    }
}

#[cfg(test)]
mod tests {

    use quick_xml::{Reader, events::Event};

    use super::LineObject;
    use crate::objects::BezierPath;

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn a_line_of_several_paths_becomes_a_line_for_each() -> TestResult {
        let object = r#"<object type="1"><tags><t k="a">b</t></tags><coords count="5">0 0;1000 0;0 0 18;5 5;7 7 16;</coords></object>"#;
        let mut reader = Reader::from_str(object);
        reader.config_mut().expand_empty_elements = true;
        assert!(matches!(reader.read_event()?, Event::Start(_)));
        let lines = LineObject::parse(&mut reader, None)?;

        let closed: Vec<_> = lines.iter().map(|line| line.geometry.is_closed()).collect();
        assert_eq!(closed, [true, false]);
        assert!(lines.iter().all(|line| line.metadata.tags.len() == 1));
        Ok(())
    }

    #[test]
    fn a_path_of_a_single_point_is_left_out() -> TestResult {
        let mut reader = Reader::from_str(r#"<object><coords count="1">0 0;</coords></object>"#);
        assert!(matches!(reader.read_event()?, Event::Start(_)));
        let lines = LineObject::parse(&mut reader, None)?;

        assert_eq!(lines, [LineObject::new(None, BezierPath::empty())]);
        Ok(())
    }
}
