//! The `<parts>` section: the map parts and the objects in them.

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::objects::MapObject;
use crate::parts::{MapPart, MapParts};
use crate::symbols::SymbolSet;
use crate::xml::Result;
use crate::xml::objects::geometry_is_empty;
use crate::xml::reader::{XmlReader, attr_or};
use crate::xml::tag::{Tag, new_line};

impl MapPart {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
        symbols: &SymbolSet,
    ) -> Result<Self> {
        let mut objects = Vec::new();
        reader.children("part", |reader, name, element| {
            if name == "object" {
                MapObject::parse(reader, element, symbols, &mut objects)?;
                // Only the last can be empty, as it is the only one then.
                objects.pop_if(|object| geometry_is_empty(object));
            }
            Ok(())
        })?;
        Ok(Self {
            name: attr_or(element, "name", String::new()),
            objects,
        })
    }

    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbols: &SymbolSet,
    ) -> Result<()> {
        let object_count = self
            .objects
            .iter()
            .filter(|object| !geometry_is_empty(object))
            .count();

        Tag::new("part")
            .attr("name", &self.name)
            .content(writer, |writer| {
                let objects = Tag::new("objects").attr("count", object_count);
                objects.content(writer, |writer| {
                    new_line(writer)?;
                    for object in &self.objects {
                        if !geometry_is_empty(object) {
                            object.write(writer, symbols)?;
                            new_line(writer)?;
                        }
                    }
                    Ok(())
                })
            })
    }
}

impl MapParts {
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbols: &SymbolSet,
    ) -> Result<()> {
        Tag::new("parts")
            .attr("count", self.0.len())
            .attr("current", 0)
            .content(writer, |writer| {
                new_line(writer)?;
                for part in &self.0 {
                    part.write(writer, symbols)?;
                    new_line(writer)?;
                }
                Ok(())
            })
    }

    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        symbols: &SymbolSet,
    ) -> Result<Self> {
        let mut parts = Vec::new();
        reader.children("parts", |reader, name, element| {
            if name == "part" {
                parts.push(MapPart::parse(reader, element, symbols)?);
            }
            Ok(())
        })?;
        Ok(Self(parts))
    }
}

#[cfg(test)]
mod tests {
    use super::MapPart;
    use crate::{symbols::SymbolSet, xml::reader::XmlReader};

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn parsed_objects_without_geometry_are_ignored() -> TestResult {
        let (mut reader, start) = XmlReader::open(
            br#"<part name="Map"><objects count="1"><object type="1"><coords count="0"></coords></object></objects></part>"#.as_slice(),
        )?;

        let part = MapPart::parse(&mut reader, &start, &SymbolSet::new("Empty"))?;

        assert!(part.is_empty());
        Ok(())
    }
}
