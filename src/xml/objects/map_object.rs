//! Objects of any kind.

use quick_xml::events::BytesStart;
use quick_xml::{Reader, Writer};

use crate::objects::{
    AreaObject, HorizontalAlign, LineObject, MapObject, PointObject, TextObject, VerticalAlign,
};
use crate::symbols::{
    AreaPathSymbolId, LinePathSymbolId, PointSymbolId, SymbolRef, SymbolSet, TextSymbolId,
};
use crate::xml::attrs::parse_attr_raw;
use crate::xml::{Error, Result};

/// Narrow the handle an object names to the kind that object can render.
fn narrow<'a, T>(symbol: Option<SymbolRef<'a>>) -> Result<Option<T>>
where
    T: TryFrom<SymbolRef<'a>, Error = crate::Error>,
{
    Ok(symbol.map(T::try_from).transpose()?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(in crate::xml) enum ObjectType {
    Point,
    Line,
    Area,
    Text,
}

impl MapObject {
    pub(in crate::xml) fn geometry_is_empty(&self) -> bool {
        match self {
            Self::Line(object) => object.geometry_is_empty(),
            Self::Area(object) => object.geometry_is_empty(),
            Self::Point(_) | Self::Text(_) => false,
        }
    }

    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_set: &SymbolSet,
    ) -> Result<()> {
        if self.geometry_is_empty() {
            return Ok(());
        }

        match self {
            Self::Point(point_object) => point_object.write(writer, symbol_set)?,
            Self::Line(line_object) => line_object.write(writer, symbol_set)?,
            Self::Area(area_object) => area_object.write(writer, symbol_set)?,
            Self::Text(text_object) => text_object.write(writer, symbol_set)?,
        }
        Ok(())
    }

    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        bytes_start: &BytesStart<'_>,
        symbols: &SymbolSet,
        is_line_element: bool,
    ) -> Result<Self> {
        let mut object_type = None;
        let mut symbol_id = None;
        let mut rotation = 0.;
        let mut h_align = HorizontalAlign::default();
        let mut v_align = VerticalAlign::default();

        for attr in bytes_start.attributes().filter_map(Result::ok) {
            match attr.key.local_name().as_ref() {
                "type" => match attr.value.as_ref() {
                    "0" => object_type = Some(ObjectType::Point),
                    "1" => object_type = Some(ObjectType::Area),
                    "4" => object_type = Some(ObjectType::Text),
                    _ => (),
                },
                "symbol" => symbol_id = parse_attr_raw::<i32>(attr.value).ok(),
                "rotation" => rotation = parse_attr_raw(attr.value).unwrap_or(rotation),
                "h_align" => h_align = parse_attr_raw(attr.value).unwrap_or(h_align),
                "v_align" => v_align = parse_attr_raw(attr.value).unwrap_or(v_align),
                _ => (),
            }
        }

        let Some(mut object_type) = object_type else {
            return Err(Error::MissingObjectType);
        };

        if is_line_element {
            object_type = ObjectType::Line;
        }

        // An inline element symbol, or the format's -1, both mean `None`.
        let symbol = if let Some(sid) = symbol_id
            && sid >= 0
        {
            Some(
                symbols
                    .find_at(usize::try_from(sid)?)
                    .ok_or(Error::UnknownObjectSymbolId(sid))?,
            )
        } else {
            None
        };

        // Mapper does not distinguish area from line objects; the symbol does.
        if object_type == ObjectType::Area
            && symbol.is_some_and(|symbol| LinePathSymbolId::try_from(symbol).is_ok())
        {
            object_type = ObjectType::Line;
        }

        match object_type {
            ObjectType::Point => Ok(Self::Point(PointObject::parse(
                reader,
                narrow::<PointSymbolId>(symbol)?,
                rotation,
            )?)),
            ObjectType::Line => Ok(Self::Line(LineObject::parse(
                reader,
                narrow::<LinePathSymbolId>(symbol)?,
            )?)),
            // do not bother sending rotation to the AreaObject as it is also given in the pattern rotation
            ObjectType::Area => Ok(Self::Area(AreaObject::parse(
                reader,
                narrow::<AreaPathSymbolId>(symbol)?,
            )?)),
            ObjectType::Text => Ok(Self::Text(TextObject::parse(
                reader,
                narrow::<TextSymbolId>(symbol)?,
                h_align,
                v_align,
                rotation,
            )?)),
        }
    }
}
