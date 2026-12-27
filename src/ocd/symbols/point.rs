//! Point symbols, and the point patterns line and area symbols embed: lists
//! of dots, circles, lines and areas.

use std::io::Cursor;

use binrw::BinRead as _;
use geo_types::{Coord, Point};

use super::icon::Picture;
use super::raw::{
    BaseSymbol, Element as FileElement, ElementHeader, ElementType, PointTail, SymbolType,
    read_elements,
};
use super::write::{SymbolBytes, Writer, has_point_symbols};
use super::{BEVEL_FLAT, PLAIN_LINE_STYLES, Reader, line_style, read_line_style};
use crate::colors::SymbolColor;
use crate::objects::{AreaObject, LineObject, PointObject};
use crate::ocd::geometry::{BothMarks, closes, read_polygon, read_rings, write_rings};
use crate::ocd::units::{FileCoord, length, to_units};
use crate::ocd::{Error, Result};
use crate::symbols::{
    AreaSymbol, CapStyle, Element, JoinStyle, LineSymbol, PointSymbol, SymbolCommon,
};
use crate::warning::Issue;
use crate::{Code, Transformable as _};

impl Reader<'_> {
    /// A point symbol.
    pub(super) fn point_symbol(
        &mut self,
        common: SymbolCommon,
        base: &BaseSymbol,
        cursor: &mut Cursor<&[u8]>,
    ) -> Result<PointSymbol> {
        let tail = PointTail::read_le(cursor)?;
        let elements = read_elements(cursor, tail.data_size)?;
        let mut symbol = self.point_pattern(common.code, &elements);
        symbol.common = common;
        symbol.is_rotatable = base.flags & BaseSymbol::ROTATABLE != 0;
        Ok(symbol)
    }

    /// The point symbol `elements` draw, for the symbol numbered `code`.
    ///
    /// As Mapper does, the first dot or circle centered on the origin becomes
    /// the symbol's own circle; every other element is embedded.
    pub(super) fn point_pattern(&mut self, code: Code, elements: &[FileElement]) -> PointSymbol {
        let mut symbol = PointSymbol::new(Code::default(), "");
        let mut own_circle_used = false;
        for element in elements {
            let header = &element.header;
            match header.element_type {
                ElementType::Dot | ElementType::Circle => {
                    let Some(circle) = self.circle(header) else {
                        continue;
                    };
                    if !own_circle_used && element.position() == Coord::zero() {
                        own_circle_used = true;
                        circle.apply_to(&mut symbol);
                    } else {
                        let mut embedded =
                            PointSymbol::new(Code::default(), "").with_rotatable(false);
                        circle.apply_to(&mut embedded);
                        symbol.elements.push(Element::Point {
                            symbol: Box::new(embedded),
                            object: Box::new(PointObject::new(None, Point(element.position()))),
                        });
                    }
                }
                ElementType::Line => {
                    if header.line_width <= 0 {
                        continue;
                    }
                    let (cap_style, join_style) = read_line_style(PLAIN_LINE_STYLES, header.flags)
                        .unwrap_or((CapStyle::Flat, JoinStyle::Bevel));
                    let line = LineSymbol::new(Code::default(), "")
                        .with_color(self.color(header.color))
                        .with_line_width(length(header.line_width))
                        .with_cap_style(cap_style)
                        .with_join_style(join_style);
                    for ring in read_rings(&element.coords) {
                        symbol.elements.push(Element::Line {
                            symbol: Box::new(line.clone()),
                            object: Box::new(LineObject::new(None, ring)),
                        });
                    }
                }
                ElementType::Area => {
                    let area =
                        AreaSymbol::new(Code::default(), "").with_color(self.color(header.color));
                    if let Some(polygon) = read_polygon(&element.coords) {
                        symbol.elements.push(Element::Area {
                            symbol: Box::new(area),
                            object: Box::new(AreaObject::new(None, polygon)),
                        });
                    }
                }
                ElementType::Unknown(_) => self.warnings.symbol(code, Issue::UnknownElementType),
            }
        }
        symbol
    }

    /// The circle a dot or circle element draws, if it draws anything.
    fn circle(&mut self, header: &ElementHeader) -> Option<Circle> {
        if header.element_type == ElementType::Dot {
            return (header.diameter > 0).then(|| Circle {
                inner_color: self.color(header.color),
                inner_radius: f64::from(header.diameter) / 2.,
                outer_color: SymbolColor::NoColor,
                outer_width: 0.,
            });
        }
        // The diameter includes the line width once; Mapper reads the radius
        // as the distance to the middle of the line.
        let line_width = f64::from(header.line_width);
        let radius = (f64::from(header.diameter) - line_width) / 2.;
        if line_width <= 0. || radius + line_width <= 0. {
            return None;
        }
        let color = self.color(header.color);
        Some(if radius > 0. {
            Circle {
                inner_color: SymbolColor::NoColor,
                inner_radius: radius,
                outer_color: color,
                outer_width: line_width,
            }
        } else {
            // The line leaves no hole: a dot.
            Circle {
                inner_color: color,
                inner_radius: radius + line_width,
                outer_color: SymbolColor::NoColor,
                outer_width: 0.,
            }
        })
    }
}

/// A point symbol's own circle, with lengths in file units.
struct Circle {
    inner_color: SymbolColor,
    inner_radius: f64,
    outer_color: SymbolColor,
    outer_width: f64,
}

impl Circle {
    fn apply_to(self, symbol: &mut PointSymbol) {
        symbol.inner_color = self.inner_color;
        symbol.inner_radius = length(self.inner_radius);
        symbol.outer_color = self.outer_color;
        symbol.outer_width = length(self.outer_width);
    }
}

/// Whether `symbol` draws nothing.
pub(crate) fn is_empty(symbol: &PointSymbol) -> bool {
    symbol.elements.is_empty()
        && (symbol.inner_color == SymbolColor::NoColor || symbol.inner_radius.get() <= 0.)
        && (symbol.outer_color == SymbolColor::NoColor || symbol.outer_width.get() <= 0.)
}

impl Writer<'_> {
    pub(super) fn point_symbol(
        &mut self,
        number: i32,
        common: &SymbolCommon,
        point: &PointSymbol,
    ) -> Result<usize> {
        let mut bytes = self.start(number, SymbolType::Point, common);
        if point.is_rotatable {
            bytes.base.flags |= BaseSymbol::ROTATABLE;
        }
        let elements = self.elements(&mut bytes, point, Coord::zero())?;
        bytes.append(&PointTail {
            data_size: data_size(&elements)?,
            reserved: 0,
        })?;
        bytes.append(&elements)?;
        self.finish(bytes, extent(&elements), Picture::point(&elements))
    }

    /// The style of a line in a point symbol: its own, or the nearest there is.
    fn element_line_style(&mut self, code: Code, line: &LineSymbol) -> u16 {
        let (cap, join) = (line.cap_style, line.join_style);
        let style = |cap, join| line_style(PLAIN_LINE_STYLES, cap, join);
        let nearest = style(cap, join).or_else(|| {
            self.warnings.symbol(code, Issue::ElementCapsAndJoins);
            if cap == CapStyle::Round || join == JoinStyle::Round {
                style(CapStyle::Round, JoinStyle::Round)
            } else {
                style(CapStyle::Flat, join)
            }
        });
        nearest.unwrap_or(BEVEL_FLAT)
    }

    /// The elements that draw `point`, placed at `offset`.
    pub(super) fn elements(
        &mut self,
        bytes: &mut SymbolBytes,
        point: &PointSymbol,
        offset: Coord,
    ) -> Result<Vec<FileElement>> {
        let code = bytes.code;
        let mut elements = Vec::new();
        let at = FileCoord::from_coord(offset)?;
        if point.inner_radius.get() > 0.
            && let Some(color) = self.color(bytes, point.inner_color)
        {
            let header = ElementHeader {
                element_type: ElementType::Dot,
                color,
                diameter: bytes.units_i16(2. * point.inner_radius.get()),
                ..ElementHeader::default()
            };
            elements.push(element_of(header, vec![at])?);
        }
        if point.outer_width.get() > 0.
            && let Some(color) = self.color(bytes, point.outer_color)
        {
            let header = ElementHeader {
                element_type: ElementType::Circle,
                color,
                line_width: bytes.units_i16(point.outer_width.get()),
                diameter: bytes.units_i16(2. * point.inner_radius.get() + point.outer_width.get()),
                ..ElementHeader::default()
            };
            elements.push(element_of(header, vec![at])?);
        }
        for element in &point.elements {
            match element {
                Element::Point { symbol, object } => {
                    if !symbol.elements.is_empty() || object.rotation != 0. {
                        self.warnings.symbol(code, Issue::NestedElements);
                    }
                    let position = offset + object.geometry.0;
                    let flat = PointSymbol {
                        elements: Vec::new(),
                        ..(**symbol).clone()
                    };
                    elements.extend(self.elements(bytes, &flat, position)?);
                }
                Element::Line { symbol, object } => {
                    let Some(color) = self.color(bytes, symbol.color) else {
                        continue;
                    };
                    if symbol.border.is_some()
                        || symbol.is_dashed
                        || symbol.start_offset.get() > 0.
                        || symbol.end_offset.get() > 0.
                        || has_point_symbols(symbol)
                    {
                        self.warnings.symbol(code, Issue::ElementLineStyle);
                    }
                    let flags = self.element_line_style(code, symbol);
                    let mut shifted = object.geometry.clone();
                    shifted.transform(|c| c + offset);
                    if closes(&shifted) {
                        self.warnings.symbol(code, Issue::OpenPathClosed);
                    }
                    let coords = write_rings([&shifted], BothMarks::AsCorner)?;
                    if coords.is_empty() {
                        continue;
                    }
                    let header = ElementHeader {
                        element_type: ElementType::Line,
                        flags,
                        color,
                        line_width: bytes.units_i16(symbol.line_width.get()),
                        ..ElementHeader::default()
                    };
                    elements.push(element_of(header, coords)?);
                }
                Element::Area { symbol, object } => {
                    let Some(color) = self.color(bytes, symbol.color) else {
                        continue;
                    };
                    if !symbol.patterns.is_empty() {
                        self.warnings.symbol(code, Issue::ElementAreaPatterns);
                    }
                    let mut shifted = object.geometry.clone();
                    shifted.transform(|c| c + offset);
                    let coords = write_rings(shifted.rings(), BothMarks::AsCorner)?;
                    if coords.is_empty() {
                        continue;
                    }
                    let header = ElementHeader {
                        element_type: ElementType::Area,
                        color,
                        ..ElementHeader::default()
                    };
                    elements.push(element_of(header, coords)?);
                }
            }
        }
        Ok(elements)
    }
}

/// An element whose header says how many coordinates it has.
fn element_of(mut header: ElementHeader, coords: Vec<FileCoord>) -> Result<FileElement> {
    header.coord_count =
        u16::try_from(coords.len()).map_err(|_too_many| Error::TooMany("element coordinates"))?;
    Ok(FileElement { header, coords })
}

/// The data size of `elements`, in 8-byte units.
pub(super) fn data_size(elements: &[FileElement]) -> Result<u16> {
    let units: usize = elements
        .iter()
        .map(|element| 2 + element.coords.len())
        .sum();
    u16::try_from(units).map_err(|_too_large| Error::TooMany("point symbol elements"))
}

/// How far `elements` reach from the origin, in file units.
pub(super) fn extent<'a>(elements: impl IntoIterator<Item = &'a FileElement>) -> i32 {
    elements
        .into_iter()
        .map(|element| {
            let reach = element
                .coords
                .iter()
                .map(|coord| {
                    let coord = coord.coord();
                    to_units(coord.x.hypot(coord.y))
                })
                .fold(0., f64::max);
            let line_width = f64::from(element.header.line_width);
            let diameter = f64::from(element.header.diameter);
            // A circle's diameter is to the middle of its ring.
            let width = match element.header.element_type {
                ElementType::Circle => f64::midpoint(diameter, line_width),
                ElementType::Dot => diameter / 2.,
                ElementType::Line | ElementType::Area | ElementType::Unknown(_) => line_width / 2.,
            };
            reach + width
        })
        .fold(0., f64::max)
        .ceil() as i32
}
