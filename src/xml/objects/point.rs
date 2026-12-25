//! Point objects.

use geo_types::Point;
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};

use super::{parse_file_coords, parse_tags, write_tags};
use crate::objects::{PointObject, Tags};
use crate::symbols::{PointSymbolId, SymbolSet};
use crate::xml::reader::XmlReader;
use crate::xml::units::{from_file_coords, to_file_coords};
use crate::xml::{Error, Result};

impl PointObject {
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_set: &SymbolSet,
    ) -> Result<()> {
        self.write_content(writer, Some(symbol_set.file_index(self.symbol)))
    }

    /// Write a full `<object>...</object>` element - used for point symbol elements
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
        let mut bs = BytesStart::new("object").with_attributes([("type", "0")]);
        if let Some(idx) = symbol_index {
            bs.push_attribute(("symbol", idx.to_string().as_str()));
        }

        // Mapper ignores it if the symbol is not rotatable.
        if self.rotation != 0. {
            bs.push_attribute(("rotation", self.rotation.to_string().as_str()));
        }
        writer.write_event(Event::Start(bs))?;
        write_tags(writer, &self.tags)?;
        let file_coord = to_file_coords(self.geometry.0)?;
        writer.write_event(Event::Start(
            BytesStart::new("coords").with_attributes([("count", "1")]),
        ))?;
        writer.write_event(Event::Text(BytesText::new(&format!(
            "{} {};",
            file_coord.x, file_coord.y
        ))))?;
        writer.write_event(Event::End(BytesEnd::new("coords")))?;
        writer.write_event(Event::End(BytesEnd::new("object")))?;
        Ok(())
    }

    /// Parse a point object through its closing `object` element.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        symbol: Option<PointSymbolId>,
        rotation: f64,
    ) -> Result<Self> {
        let mut tags = Tags::default();
        let mut coords = Vec::new();
        reader.children("object", |reader, name, _| {
            match name {
                "tags" => parse_tags(reader, &mut tags)?,
                "coords" => parse_file_coords(&reader.text()?, &mut coords)?,
                _ => (),
            }
            Ok(())
        })?;
        let &(position, _) = coords.last().ok_or(Error::MissingElement("coords"))?;
        Ok(Self {
            tags,
            rotation,
            symbol,
            geometry: Point(from_file_coords(position)),
        })
    }
}
