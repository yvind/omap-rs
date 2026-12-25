//! Point objects.

use geo_types::Point;
use quick_xml::Writer;

use super::{parse_file_coords, parse_tags, write_file_coords, write_tags};
use crate::objects::{PointObject, Tags};
use crate::symbols::PointSymbolId;
use crate::xml::reader::XmlReader;
use crate::xml::tag::Tag;
use crate::xml::units::{from_file_coords, to_file_coords};
use crate::xml::{Error, Result};

impl PointObject {
    /// Writes the object. Only one in the map names its `symbol`.
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol: Option<i32>,
    ) -> Result<()> {
        let position = to_file_coords(self.geometry.0)?;
        Tag::new("object")
            .attr("type", 0)
            .optional("symbol", symbol)
            // Mapper ignores it if the symbol is not rotatable.
            .nonzero("rotation", self.rotation)
            .content(writer, |writer| {
                write_tags(writer, &self.tags)?;
                write_file_coords(writer, &[(position, 0)])
            })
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
