//! Point symbols and their elements.

use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, Event};

use crate::Code;
use crate::colors::ColorSet;
use crate::objects::{AreaObject, LineObject, PointObject};
use crate::symbols::{Element, PointSymbol, Symbol, SymbolCommon, SymbolKind};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr, attr_or, color, length};
use crate::xml::{Error, Result};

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

    /// Reads a symbol and the object it draws, in that order. A line of several paths
    /// becomes an element for each.
    fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        colors: &FileColors,
    ) -> Result<Vec<Self>> {
        // Mapper does not distinguish area from line objects; the symbol does.
        let mut symbol = None;
        let mut parsed = None;
        reader.children("element", |reader, name, element| {
            match name {
                "symbol" => symbol = Some(Symbol::parse(reader, element, colors)?.0),
                "object" => {
                    let object_type = attr(element, "type")?.unwrap_or(u8::MAX);
                    parsed = Some(match (symbol.take(), object_type) {
                        (Some(Symbol::Point(symbol)), 0) => {
                            let rotation = attr_or(element, "rotation", 0.);
                            let object = Box::new(PointObject::parse(reader, None, rotation)?);
                            vec![Self::Point { symbol, object }]
                        }
                        (Some(Symbol::Line(symbol)), 1) => {
                            let lines = LineObject::parse(reader, None)?;
                            let symbols = std::iter::repeat_n(symbol, lines.len());
                            let elements = symbols.zip(lines).map(|(symbol, line)| Self::Line {
                                symbol,
                                object: Box::new(line),
                            });
                            elements.collect()
                        }
                        (Some(Symbol::Area(symbol)), 1) => vec![Self::Area {
                            symbol,
                            object: Box::new(AreaObject::parse(reader, None)?),
                        }],
                        _ => return Err(Error::ElementSymbolObjectMismatch),
                    });
                }
                _ => (),
            }
            Ok(())
        })?;
        parsed.ok_or(Error::MissingElement("object"))
    }
}

impl PointSymbol {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        colors: &FileColors,
        common: SymbolCommon,
    ) -> Result<Self> {
        let mut symbol = Self {
            common,
            is_rotatable: false,
            ..Self::new(Code::default(), "")
        };
        reader.children("symbol", |reader, name, element| {
            match name {
                "description" => symbol.common.description = reader.text()?,
                "point_symbol" => {
                    symbol.is_rotatable = attr(element, "rotatable")?.unwrap_or(false);
                    symbol.inner_radius = length(element, "inner_radius", 0)?;
                    symbol.inner_color = color(element, "inner_color", colors)?;
                    symbol.outer_width = length(element, "outer_width", 0)?;
                    symbol.outer_color = color(element, "outer_color", colors)?;
                }
                "element" => symbol.elements.extend(Element::parse(reader, colors)?),
                "icon" => symbol.common.custom_icon = attr(element, "src")?,
                _ => (),
            }
            Ok(())
        })?;
        Ok(symbol)
    }

    /// Reads the point symbol in the element `parent`.
    pub(in crate::xml) fn parse_in<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        parent: &'static str,
        colors: &FileColors,
    ) -> Result<Option<Box<Self>>> {
        let mut symbol = None;
        reader.children(parent, |reader, name, element| {
            if name == "symbol" {
                let common = SymbolCommon::parse(element);
                symbol = Some(Box::new(Self::parse(reader, colors, common)?));
            }
            Ok(())
        })?;
        Ok(symbol)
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
    use quick_xml::Writer;

    use super::{Element, PointSymbol};
    use crate::{
        Code,
        colors::ColorSet,
        objects::{AreaObject, BezierPath, BezierPolygon, LineObject, PointObject},
        symbols::{AreaSymbol, LineSymbol, SymbolCommon},
        xml::reader::XmlReader,
    };

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    /// `value` written and read again.
    fn round_trip(symbol: &PointSymbol) -> TestResult<PointSymbol> {
        let mut writer = Writer::new(Vec::new());
        symbol.write(&mut writer, &ColorSet::default())?;
        let xml = String::from_utf8(writer.into_inner())?;

        let (mut reader, start) = XmlReader::open(xml.as_bytes())?;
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
        for tags in [&mut point.tags, &mut line.tags, &mut area.tags] {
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
