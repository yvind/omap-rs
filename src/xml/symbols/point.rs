//! Point symbols and their elements.

use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::{Reader, Writer};

use crate::NonNegativeF64;
use crate::colors::{ColorSet, SymbolColor};
use crate::objects::{AreaObject, LineObject, PointObject};
use crate::symbols::{AreaSymbol, Element, LineSymbol, PointSymbol, SymbolCommon, SymbolKind};
use crate::xml::attrs::try_get_attr_raw;
use crate::xml::colors::FileColors;
use crate::xml::read_text;
use crate::xml::{Error, Result, Section};

/// Temporary enum used during element parsing
enum ElementSymbolData {
    Point(Box<PointSymbol>),
    Line(Box<LineSymbol>),
    Area(Box<AreaSymbol>),
}

/// Temporary enum used during element parsing
enum ElementObjectData {
    Point(Box<PointObject>),
    Line(Vec<LineObject>),
    Area(Box<AreaObject>),
}

impl Element {
    fn write<W: std::io::Write>(&self, writer: &mut Writer<W>, color_set: &ColorSet) -> Result<()> {
        writer.write_event(Event::Start(BytesStart::new("element")))?;
        match self {
            Self::Point { symbol, object } => {
                symbol.write(writer, color_set)?;
                object.write_as_element(writer)?;
            }
            Self::Line { symbol, object } => {
                symbol.write(writer, color_set)?;
                object.write_as_element(writer)?;
            }
            Self::Area { symbol, object } => {
                symbol.write(writer, color_set)?;
                object.write_as_element(writer)?;
            }
        }
        writer.write_event(Event::End(BytesEnd::new("element")))?;
        Ok(())
    }

    /// Parse a single element inside `point_symbol`
    fn parse_element<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        color_set: &FileColors,
    ) -> Result<Vec<Self>> {
        let mut symbol_data = None;
        let mut object_data = None;
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(e) => match e.local_name().as_ref() {
                    "symbol" => {
                        let sym_type = try_get_attr_raw(&e, "type")?.unwrap_or(0_u8);
                        let common = SymbolCommon::parse(&e);
                        symbol_data = Some(match sym_type {
                            1 => ElementSymbolData::Point(Box::new(PointSymbol::parse(
                                reader, color_set, common,
                            )?)),
                            2 => ElementSymbolData::Line(Box::new(LineSymbol::parse(
                                reader, color_set, common,
                            )?)),
                            4 => ElementSymbolData::Area(Box::new(AreaSymbol::parse(
                                reader, color_set, common,
                            )?)),
                            _ => return Err(Error::UnknownElementSymbolType(sym_type)),
                        });
                    }
                    "object" => {
                        let obj_type = try_get_attr_raw(&e, "type")?.unwrap_or(6_u8);
                        object_data = Some(match obj_type {
                            0 => ElementObjectData::Point(Box::new(PointObject::parse(
                                reader,
                                None,
                                try_get_attr_raw(&e, "rotation")
                                    .ok()
                                    .flatten()
                                    .unwrap_or(0.),
                            )?)),
                            1 => match &symbol_data {
                                Some(s) => match s {
                                    ElementSymbolData::Line(_) => {
                                        ElementObjectData::Line(LineObject::parse(reader, None)?)
                                    }
                                    ElementSymbolData::Area(_) => ElementObjectData::Area(
                                        Box::new(AreaObject::parse(reader, None)?),
                                    ),
                                    ElementSymbolData::Point(_) => {
                                        return Err(Error::ElementSymbolObjectMismatch);
                                    }
                                },
                                None => return Err(Error::ElementObjectBeforeSymbol),
                            },
                            _ => return Err(Error::UnknownElementObjectType(obj_type)),
                        });
                    }
                    _ => {}
                },
                Event::End(e) if e.local_name().as_ref() == "element" => {
                    break;
                }
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::Element));
                }
                _ => {}
            }
        }
        if let Some(sd) = symbol_data
            && let Some(od) = object_data
        {
            match (sd, od) {
                (
                    ElementSymbolData::Point(point_symbol),
                    ElementObjectData::Point(point_object),
                ) => {
                    return Ok(vec![Self::Point {
                        symbol: point_symbol,
                        object: point_object,
                    }]);
                }
                (ElementSymbolData::Line(line_symbol), ElementObjectData::Line(line_objects)) => {
                    let symbols = std::iter::repeat_n(line_symbol, line_objects.len());
                    let elements = symbols.zip(line_objects);
                    return Ok(elements
                        .map(|(symbol, object)| Self::Line {
                            symbol,
                            object: Box::new(object),
                        })
                        .collect());
                }
                (ElementSymbolData::Area(area_symbol), ElementObjectData::Area(area_object)) => {
                    return Ok(vec![Self::Area {
                        symbol: area_symbol,
                        object: area_object,
                    }]);
                }
                _ => {
                    return Err(Error::ElementSymbolObjectMismatch);
                }
            }
        }
        Err(Error::MissingElementData)
    }
}

impl PointSymbol {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        color_set: &FileColors,
        mut common: SymbolCommon,
    ) -> Result<Self> {
        let mut is_rotatable = false;
        let mut inner_radius = NonNegativeF64::default();
        let mut inner_color = SymbolColor::NoColor;
        let mut outer_width = NonNegativeF64::default();
        let mut outer_color = SymbolColor::NoColor;
        let mut elements = Vec::new();

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(e) => match e.local_name().as_ref() {
                    "description" => common.description = read_text(reader)?,
                    "point_symbol" => {
                        is_rotatable = try_get_attr_raw(&e, "rotatable")?.unwrap_or(is_rotatable);
                        inner_radius = NonNegativeF64::from_file_value(
                            try_get_attr_raw(&e, "inner_radius")?.unwrap_or(0),
                        );
                        inner_color = SymbolColor::from_index(
                            try_get_attr_raw(&e, "inner_color")?.unwrap_or(-1),
                            color_set,
                        );
                        outer_width = NonNegativeF64::from_file_value(
                            try_get_attr_raw(&e, "outer_width")?.unwrap_or(0),
                        );
                        outer_color = SymbolColor::from_index(
                            try_get_attr_raw(&e, "outer_color")?.unwrap_or(-1),
                            color_set,
                        );
                    }
                    "element" => elements.extend(Element::parse_element(reader, color_set)?),
                    "icon" => common.custom_icon = try_get_attr_raw(&e, "src")?,
                    _ => {}
                },
                Event::End(e) if e.local_name().as_ref() == "symbol" => {
                    break;
                }
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::PointSymbol));
                }
                _ => {}
            }
        }

        Ok(Self {
            common,
            is_rotatable,
            elements,
            inner_color,
            outer_color,
            inner_radius,
            outer_width,
        })
    }

    /// Write this symbol on its own, for the sub-symbol positions that
    /// [`Symbol::write`] does not reach: private components of a combined symbol,
    /// and point-symbol elements.
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        color_set: &ColorSet,
    ) -> Result<()> {
        self.common
            .write_open(writer, SymbolKind::Point.type_id(), None)?;
        self.write_body(writer, color_set)?;
        self.common.write_close(writer)
    }

    /// Write the type-specific body, between the halves of the shared
    /// `<symbol>` frame written by [`Symbol::write`].
    pub(in crate::xml) fn write_body<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        color_set: &ColorSet,
    ) -> Result<()> {
        let mut bs = BytesStart::new("point_symbol");
        if self.is_rotatable {
            bs.push_attribute(("rotatable", "true"));
        }
        bs.push_attribute((
            "inner_radius",
            self.inner_radius.to_file_value()?.to_string().as_str(),
        ));
        bs.push_attribute((
            "inner_color",
            self.inner_color.to_index(color_set).to_string().as_str(),
        ));
        bs.push_attribute((
            "outer_width",
            self.outer_width.to_file_value()?.to_string().as_str(),
        ));
        bs.push_attribute((
            "outer_color",
            self.outer_color.to_index(color_set).to_string().as_str(),
        ));
        bs.push_attribute(("elements", self.elements.len().to_string().as_str()));
        writer.write_event(Event::Start(bs))?;

        for element in &self.elements {
            element.write(writer, color_set)?;
        }

        writer.write_event(Event::End(BytesEnd::new("point_symbol")))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use geo_types::{LineString, Point, Polygon};
    use quick_xml::{Reader, Writer, events::Event};

    use super::{Element, PointSymbol};
    use crate::{
        Code,
        colors::ColorSet,
        objects::{AreaObject, BezierPath, BezierPolygon, LineObject, PointObject},
        symbols::{AreaSymbol, LineSymbol, SymbolCommon},
    };

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    /// `value` written and read again.
    fn round_trip(symbol: &PointSymbol) -> TestResult<PointSymbol> {
        let mut writer = Writer::new(Vec::new());
        symbol.write(&mut writer, &ColorSet::default())?;
        let xml = String::from_utf8(writer.into_inner())?;

        let mut reader = Reader::from_str(&xml);
        reader.config_mut().expand_empty_elements = true;
        let Event::Start(start) = reader.read_event()? else {
            panic!("starts with the symbol");
        };
        Ok(PointSymbol::parse(
            &mut reader,
            &Default::default(),
            SymbolCommon::parse(&start),
        )?)
    }

    /// Even one that draws nothing, as Mapper does.
    #[test]
    fn elements_are_read_as_they_were_written() -> TestResult {
        let mut point = PointObject::new(None, Point::new(1., 2.));
        point.rotation = 0.5;
        let path = LineString::from(vec![(0., 0.), (1., 0.), (1., 1.), (0., 0.)]);
        let mut line = LineObject::new(None, path.clone());
        let mut area = AreaObject::new(None, Polygon::new(path, Vec::new()));
        for tags in [
            &mut point.metadata.tags,
            &mut line.metadata.tags,
            &mut area.metadata.tags,
        ] {
            let _old = tags.insert("key".to_owned(), "a < b".to_owned());
        }
        let line_symbol = || Box::new(LineSymbol::new(Code::new(2, 0, 0), "line"));
        let area_symbol = || Box::new(AreaSymbol::new(Code::new(3, 0, 0), "area"));
        let elements = [
            Element::Point {
                symbol: Box::new(PointSymbol::new(Code::new(1, 2, 0), "without color")),
                object: Box::new(point),
            },
            Element::Line {
                symbol: line_symbol(),
                object: Box::new(line),
            },
            Element::Line {
                symbol: line_symbol(),
                object: Box::new(LineObject::new(None, BezierPath::empty())),
            },
            Element::Area {
                symbol: area_symbol(),
                object: Box::new(area),
            },
            Element::Area {
                symbol: area_symbol(),
                object: Box::new(AreaObject::new(None, BezierPolygon::empty())),
            },
        ];
        let symbol = elements.into_iter().fold(
            PointSymbol::new(Code::new(1, 0, 0), "point"),
            PointSymbol::with_element,
        );

        assert_eq!(round_trip(&symbol)?, symbol);
        Ok(())
    }
}
