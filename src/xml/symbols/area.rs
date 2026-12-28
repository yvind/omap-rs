//! Area symbols and their fill patterns.

use std::str::FromStr;

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::Code;
use crate::colors::ColorSet;
use crate::symbols::{
    AreaSymbol, ClippingOption, FillPattern, Irregularity, PatternKind, PointSymbol, SymbolCommon,
    SymbolKind,
};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr, bad_attribute, color, length, required};
use crate::xml::tag::Tag;
use crate::xml::{Error, Result};

impl FromStr for ClippingOption {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "0" => Ok(Self::ClipElementsAtBoundary),
            "1" => Ok(Self::NoClippingIfCompletelyInside),
            "2" => Ok(Self::NoClippingIfCenterInside),
            "3" => Ok(Self::NoClippingIfPartiallyInside),
            _ => Err(Error::Malformed(format!("unknown clipping option {s:?}"))),
        }
    }
}

impl FillPattern {
    fn parse<R: std::io::BufRead>(
        element: &BytesStart<'_>,
        reader: &mut XmlReader<R>,
        colors: &FileColors,
    ) -> Result<Self> {
        let point = PointSymbol::parse_in(reader, "pattern", colors)?;
        Ok(Self {
            angle: attr(element, "angle")?.unwrap_or(0.),
            line_spacing: length(element, "line_spacing", 0)?,
            line_offset: length(element, "line_offset", 0)?,
            rotatable: attr(element, "rotatable")?.unwrap_or(false),
            kind: match required::<u8>(element, "type")? {
                1 => PatternKind::Lines {
                    color: color(element, "color", colors)?,
                    width: length(element, "line_width", 0)?,
                },
                2 => PatternKind::Points {
                    point: *point.ok_or(Error::MissingElement("symbol"))?,
                    distance: length(element, "point_distance", 0)?,
                    offset_along_line: length(element, "offset_along_line", 0)?,
                    clip_options: attr(element, "no_clipping")?.unwrap_or_default(),
                    irregularity: Irregularity::default(),
                },
                unknown => return Err(bad_attribute(element, "type", unknown)),
            },
        })
    }

    fn write<W: std::io::Write>(&self, writer: &mut Writer<W>, color_set: &ColorSet) -> Result<()> {
        let (pattern_type, clip_options) = match self.kind {
            PatternKind::Lines { .. } => (1, ClippingOption::default()),
            PatternKind::Points { clip_options, .. } => (2, clip_options),
        };
        let is_clipped = clip_options == ClippingOption::ClipElementsAtBoundary;
        let tag = Tag::new("pattern")
            .attr("type", pattern_type)
            .attr("angle", self.angle)
            .optional("no_clipping", (!is_clipped).then_some(clip_options as u8))
            .flag("rotatable", self.rotatable)
            .length("line_spacing", self.line_spacing)?
            .length("line_offset", self.line_offset)?;
        match &self.kind {
            PatternKind::Lines { color, width } => tag
                .attr("offset_along_line", 0)
                .attr("color", color.to_index(color_set))
                .length("line_width", *width)?
                .empty(writer),
            PatternKind::Points {
                point,
                distance,
                offset_along_line,
                ..
            } => tag
                .length("offset_along_line", *offset_along_line)?
                .length("point_distance", *distance)?
                .content(writer, |writer| point.write(writer, color_set)),
        }
    }
}

impl AreaSymbol {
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
                "area_symbol" => {
                    symbol.color = color(element, "inner_color", colors)?;
                    symbol.minimum_area = length(element, "min_area", 0)?;
                    symbol.is_rotatable = attr(element, "rotatable")?.unwrap_or(false);
                }
                "pattern" => {
                    let pattern = FillPattern::parse(element, reader, colors)?;
                    symbol.patterns.push(pattern);
                }
                "icon" => symbol.common.custom_icon = attr(element, "src")?,
                _ => (),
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
        self.common.write(writer, SymbolKind::Area, None, |writer| {
            self.write_body(writer, color_set)
        })
    }

    pub(in crate::xml) fn write_body<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        color_set: &ColorSet,
    ) -> Result<()> {
        Tag::new("area_symbol")
            .attr("inner_color", self.color.to_index(color_set))
            .length("min_area", self.minimum_area)?
            .flag("rotatable", self.is_rotatable)
            .attr("patterns", self.patterns.len())
            .content(writer, |writer| {
                for pattern in &self.patterns {
                    pattern.write(writer, color_set)?;
                }
                Ok(())
            })
    }
}
