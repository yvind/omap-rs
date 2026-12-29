//! Objects of any kind.

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::objects::{
    AreaObject, HorizontalAlign, LineObject, MapObject, ObjectKind, PointObject, TextObject,
    VerticalAlign,
};
use crate::symbols::{LinePathSymbolId, Symbol, SymbolId, SymbolSet};
use crate::xml::reader::{XmlReader, attr_or, bad_attribute, required};
use crate::xml::{Error, Result};
use crate::{Entry, Handle};

/// The symbol of an object, as a handle to the kinds the object can have.
fn narrow<I: Handle<Item = Symbol>>(
    symbol: Option<Entry<'_, SymbolId, Symbol>>,
    object: ObjectKind,
) -> Result<Option<I>> {
    let Some(symbol) = symbol else {
        return Ok(None);
    };
    let found = symbol.kind();
    let id = symbol
        .narrow()
        .ok_or(Error::SymbolKindMismatch { object, found })?;
    Ok(Some(id))
}

impl MapObject {
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_set: &SymbolSet,
    ) -> Result<()> {
        match self {
            Self::Point(point) => point.write(writer, Some(symbol_set.file_index(point.symbol))),
            Self::Line(line) => line.write(writer, Some(symbol_set.file_index(line.symbol))),
            Self::Area(area) => area.write(writer, Some(symbol_set.file_index(area.symbol))),
            Self::Text(text) => text.write(writer, symbol_set.file_index(text.symbol)),
            Self::Rectangle(rectangle) => rectangle.write(writer, symbol_set),
        }
    }

    /// Parse an object into `objects`. A line of several paths becomes one for each.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
        symbols: &SymbolSet,
        objects: &mut Vec<Self>,
    ) -> Result<()> {
        // Mapper writes -1 for an object without a symbol.
        let index = usize::try_from(attr_or(element, "symbol", -1)).ok();
        let symbol = index
            .map(|index| symbols.at(index).ok_or(Error::UnknownSymbol(index)))
            .transpose()?;
        let rotation = attr_or(element, "rotation", 0.);

        let object = match required::<u8>(element, "type")? {
            0 => PointObject::parse(reader, narrow(symbol, ObjectKind::Point)?, rotation)?.into(),
            // Mapper does not distinguish area from line objects; the symbol does.
            1 if symbol.is_some_and(|symbol| symbol.narrow::<LinePathSymbolId>().is_some()) => {
                let lines = LineObject::parse(reader, narrow(symbol, ObjectKind::Line)?)?;
                objects.extend(lines.into_iter().map(Self::Line));
                return Ok(());
            }
            // The rotation is also given in the pattern rotation.
            1 => AreaObject::parse(reader, narrow(symbol, ObjectKind::Area)?)?.into(),
            4 => TextObject::parse(
                reader,
                narrow(symbol, ObjectKind::Text)?,
                attr_or(element, "h_align", HorizontalAlign::default()),
                attr_or(element, "v_align", VerticalAlign::default()),
                rotation,
            )?
            .into(),
            unknown => return Err(bad_attribute(element, "type", unknown)),
        };
        objects.push(object);
        Ok(())
    }
}
