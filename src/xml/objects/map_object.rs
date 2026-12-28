//! Objects of any kind.

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::objects::{
    AreaObject, HorizontalAlign, LineObject, MapObject, PointObject, TextObject, VerticalAlign,
};
use crate::symbols::{
    AreaPathSymbolId, LinePathSymbolId, PointSymbolId, SymbolRef, SymbolSet, TextSymbolId,
};
use crate::xml::reader::{XmlReader, attr_or, bad_attribute, required};
use crate::xml::{Error, Result};

/// Narrow the handle an object names to the kind that object can render.
fn narrow<'a, T>(symbol: Option<SymbolRef<'a>>) -> Result<Option<T>>
where
    T: TryFrom<SymbolRef<'a>, Error = crate::Error>,
{
    Ok(symbol.map(T::try_from).transpose()?)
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
            .map(|index| symbols.find_at(index).ok_or(Error::UnknownSymbol(index)))
            .transpose()?;
        let rotation = attr_or(element, "rotation", 0.);

        let object = match required::<u8>(element, "type")? {
            0 => PointObject::parse(reader, narrow::<PointSymbolId>(symbol)?, rotation)?.into(),
            // Mapper does not distinguish area from line objects; the symbol does.
            1 if symbol.is_some_and(|symbol| LinePathSymbolId::try_from(symbol).is_ok()) => {
                let lines = LineObject::parse(reader, narrow(symbol)?)?;
                objects.extend(lines.into_iter().map(Self::Line));
                return Ok(());
            }
            // The rotation is also given in the pattern rotation.
            1 => AreaObject::parse(reader, narrow::<AreaPathSymbolId>(symbol)?)?.into(),
            4 => TextObject::parse(
                reader,
                narrow::<TextSymbolId>(symbol)?,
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
