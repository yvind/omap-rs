//! Line objects.

use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::{Reader, Writer};

use super::{COORD_FLAGS_RING_END, bezier_from_file_coords, file_coords_from_bezier};
use crate::objects::{BezierPath, LineObject};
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

    fn write_content<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_index: Option<i32>,
    ) -> Result<()> {
        if self.geometry_is_empty() {
            return Ok(());
        }

        let mut start = BytesStart::new("object").with_attributes([("type", "1")]);
        if let Some(symbol_index) = symbol_index {
            start.push_attribute(("symbol", symbol_index.to_string().as_str()));
        }
        writer.write_event(Event::Start(start))?;

        if !self.tags().is_empty() && symbol_index.is_some() {
            super::write_tags(writer, self.tags())?;
        }

        let final_flags = if self.geometry.is_closed() {
            COORD_FLAGS_RING_END
        } else {
            0
        };
        let coords = file_coords_from_bezier(&self.geometry, final_flags)?;
        super::write_file_coords(writer, &coords)?;
        writer.write_event(Event::End(BytesEnd::new("object")))?;
        Ok(())
    }

    /// Parse a line object through its closing `object` element.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        symbol: Option<LinePathSymbolId>,
    ) -> Result<Self> {
        let mut tags = None;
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
                    "tags" => tags = super::parse_tags(reader)?,
                    _ => (),
                },
                Event::End(end) if end.local_name().as_ref() == "object" => break,
                Event::Text(text) => super::parse_file_coords(text.as_ref(), &mut file_coords)?,
                Event::Eof => return Err(Error::UnexpectedEof(Section::LineObject)),
                _ => (),
            }
        }

        Ok(Self {
            tags,
            symbol,
            geometry: bezier_from_file_coords(&file_coords).unwrap_or_else(BezierPath::empty),
        })
    }
}

#[cfg(test)]
mod tests {

    use quick_xml::{Reader, Writer, events::Event};

    use super::LineObject;
    use crate::{NonNegativeF64, objects::BezierSegment};
    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn parsed_line_owns_exact_beziers_and_dash_points() -> TestResult {
        let mut reader = Reader::from_str(
            r#"<object><coords count="4">0 0 33;0 1000;1000 1000;1000 0 32;</coords></object>"#,
        );
        assert!(matches!(reader.read_event()?, Event::Start(_)));

        let line = LineObject::parse(&mut reader, None)?;
        assert!(matches!(
            line.geometry.geometry().segments().next(),
            Some(BezierSegment::Bezier(_))
        ));
        assert_eq!(line.geometry.vertex_is_dash_point(), [true, true]);
        assert_eq!(
            line.geometry.num_vertices(),
            line.geometry.num_segments() + 1
        );

        let flattened = line.flatten(NonNegativeF64::clamped_from(0.1))?;
        assert_eq!(
            flattened.vertex_is_dash_point().len(),
            flattened.geometry().0.len()
        );
        assert_eq!(flattened.num_vertices(), flattened.num_segments() + 1);
        assert_eq!(flattened.vertex_is_dash_point().first(), Some(&true));
        assert_eq!(flattened.vertex_is_dash_point().last(), Some(&true));

        let mut writer = Writer::new(Vec::new());
        line.write_content(&mut writer, None)?;
        let output = String::from_utf8(writer.into_inner())?;
        assert!(output.contains("0 0 33;0 1000;1000 1000;1000 0 32;"));
        Ok(())
    }

    #[test]
    fn parsed_empty_line_is_not_written() -> TestResult {
        let mut reader = Reader::from_str(r#"<object><coords count="1">0 0;</coords></object>"#);
        assert!(matches!(reader.read_event()?, Event::Start(_)));
        let line = LineObject::parse(&mut reader, None)?;

        assert!(line.geometry.is_empty());
        let mut writer = Writer::new(Vec::new());
        line.write_content(&mut writer, None)?;
        assert!(writer.into_inner().is_empty());
        Ok(())
    }
}
