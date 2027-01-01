//! The `<parts>` section: the map parts and the objects in them.

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::Collection;
use crate::objects::{MapObject, MapObjects};
use crate::parts::{MapPart, MapPartId, MapParts};
use crate::symbols::SymbolSet;
use crate::warning::{Issue, Warnings};
use crate::xml::Result;
use crate::xml::objects::geometry_is_empty;
use crate::xml::reader::{XmlReader, attr_or};
use crate::xml::tag::{Tag, new_line};

impl MapParts {
    /// Writes the parts and their objects, except those without geometry.
    /// Every object must be in a part here, which [`crate::Omap::validate`]
    /// checks.
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        objects: &MapObjects,
        symbols: &SymbolSet,
    ) -> Result<()> {
        let mut by_part: Vec<Vec<&MapObject>> = vec![Vec::new(); self.len()];
        for placed in objects.placed() {
            if let Some(position) = self.position(placed.part)
                && !geometry_is_empty(&placed.object)
            {
                by_part[position].push(&placed.object);
            }
        }
        Tag::new("parts")
            .attr("count", self.len())
            .attr("current", self.position(self.current).unwrap_or_default())
            .content(writer, |writer| {
                new_line(writer)?;
                for (part, objects) in self.values().zip(by_part) {
                    let part = Tag::new("part").attr("name", &part.name);
                    part.content(writer, |writer| write_objects(writer, &objects, symbols))?;
                    new_line(writer)?;
                }
                Ok(())
            })
    }

    /// Reads the parts and their objects, except those without geometry, which
    /// are warned about. A missing or unreadable current part reads as the first.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
        symbols: &SymbolSet,
        warnings: &mut Warnings,
    ) -> Result<(Self, MapObjects)> {
        let mut parts = Collection::<MapPartId>::default();
        let mut objects = MapObjects::new();
        // A line of several paths is read as one object for each.
        let mut read = Vec::new();
        let mut index = 0;
        reader.children("parts", |reader, name, element| {
            if name != "part" {
                return Ok(());
            }
            let part = parts.push(MapPart::new(attr_or(element, "name", String::new())));
            reader.children("part", |reader, name, element| {
                if name == "object" {
                    MapObject::parse(reader, element, symbols, &mut read)?;
                    read.retain(|object| !geometry_is_empty(object));
                    if read.is_empty() {
                        warnings.object(index, Issue::ObjectWithoutGeometry);
                    }
                    for object in read.drain(..) {
                        objects.add(part, object);
                    }
                    index += 1;
                }
                Ok(())
            })
        })?;
        // Mapper always writes a part. A file without one has one empty part.
        let current = parts
            .at(attr_or(element, "current", 0))
            .or_else(|| parts.at(0));
        let Some(current) = current.map(|part| part.id()) else {
            return Ok((Self::new(), objects));
        };
        Ok((Self { parts, current }, objects))
    }
}

fn write_objects<W: std::io::Write>(
    writer: &mut Writer<W>,
    objects: &[&MapObject],
    symbols: &SymbolSet,
) -> Result<()> {
    Tag::new("objects")
        .attr("count", objects.len())
        .content(writer, |writer| {
            new_line(writer)?;
            for object in objects {
                object.write(writer, symbols)?;
                new_line(writer)?;
            }
            Ok(())
        })
}
