//! Area symbols and their fill patterns.

use std::str::FromStr;

use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, Event};

use crate::Code;
use crate::colors::ColorSet;
use crate::symbols::{
    AreaSymbol, ClippingOption, FillPattern, Irregularity, PointSymbol, SymbolCommon, SymbolKind,
};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr, color, length};
use crate::xml::{Error, Result};

impl FromStr for ClippingOption {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "0" => Ok(Self::ClipElementsAtBoundary),
            "1" => Ok(Self::NoClippingIfCompletelyInside),
            "2" => Ok(Self::NoClippingIfCenterInside),
            "3" => Ok(Self::NoClippingIfPartiallyInside),
            _ => Err(Error::UnknownClippingOption),
        }
    }
}

impl FillPattern {
    fn parse<R: std::io::BufRead>(
        element: &BytesStart<'_>,
        reader: &mut XmlReader<R>,
        colors: &FileColors,
    ) -> Result<Self> {
        let angle = attr(element, "angle")?.unwrap_or(0.);
        let clip_options = attr(element, "no_clipping")?.unwrap_or_default();
        let rotatable = attr(element, "rotatable")?.unwrap_or(false);
        let line_spacing = length(element, "line_spacing", 0)?;
        let line_offset = length(element, "line_offset", 0)?;
        let offset_along_line = length(element, "offset_along_line", 0)?;
        let point = PointSymbol::parse_in(reader, "pattern", colors)?;

        match attr(element, "type")?.unwrap_or(0) {
            1 => Ok(Self::LinePattern {
                angle,
                line_spacing,
                line_offset,
                line_color: color(element, "color", colors)?,
                line_width: length(element, "line_width", 0)?,
                rotatable,
            }),
            2 => Ok(Self::PointPattern {
                clip_options,
                angle,
                line_spacing,
                line_offset,
                offset_along_line,
                point_distance: length(element, "point_distance", 0)?,
                point: *point.ok_or(Error::MissingElement("symbol"))?,
                irregularity: Irregularity::default(),
                rotatable,
            }),
            unknown => Err(Error::UnknownFillPatternType(unknown)),
        }
    }

    fn write<W: std::io::Write>(&self, writer: &mut Writer<W>, color_set: &ColorSet) -> Result<()> {
        match self {
            Self::LinePattern {
                angle,
                line_spacing,
                line_offset,
                line_color,
                line_width,
                rotatable,
            } => {
                let mut bs = BytesStart::new("pattern")
                    .with_attributes([("type", "1"), ("angle", angle.to_string().as_str())]);
                if *rotatable {
                    bs.push_attribute(("rotatable", "true"));
                }
                bs.push_attribute((
                    "line_spacing",
                    line_spacing.to_file_value()?.to_string().as_str(),
                ));
                bs.push_attribute((
                    "line_offset",
                    line_offset.to_file_value()?.to_string().as_str(),
                ));
                bs.push_attribute(("offset_along_line", "0"));
                bs.push_attribute(("color", line_color.to_index(color_set).to_string().as_str()));
                bs.push_attribute((
                    "line_width",
                    line_width.to_file_value()?.to_string().as_str(),
                ));
                writer.write_event(Event::Empty(bs))?;
            }
            Self::PointPattern {
                clip_options,
                angle,
                line_spacing,
                line_offset,
                offset_along_line,
                point_distance,
                point,
                irregularity: _,
                rotatable,
            } => {
                let mut bs = BytesStart::new("pattern")
                    .with_attributes([("type", "2"), ("angle", angle.to_string().as_str())]);
                if *clip_options as u8 > 0 {
                    bs.push_attribute(("no_clipping", (*clip_options as u8).to_string().as_str()));
                }
                if *rotatable {
                    bs.push_attribute(("rotatable", "true"));
                }
                bs.push_attribute((
                    "line_spacing",
                    line_spacing.to_file_value()?.to_string().as_str(),
                ));
                bs.push_attribute((
                    "line_offset",
                    line_offset.to_file_value()?.to_string().as_str(),
                ));
                bs.push_attribute((
                    "offset_along_line",
                    offset_along_line.to_file_value()?.to_string().as_str(),
                ));
                bs.push_attribute((
                    "point_distance",
                    point_distance.to_file_value()?.to_string().as_str(),
                ));
                writer.write_event(Event::Start(bs))?;
                point.write(writer, color_set)?;
                writer.write_event(Event::End(BytesEnd::new("pattern")))?;
            }
        }
        Ok(())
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
        self.common
            .write_open(writer, SymbolKind::Area.type_id(), None)?;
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
        let mut bs = BytesStart::new("area_symbol");
        bs.push_attribute((
            "inner_color",
            self.color.to_index(color_set).to_string().as_str(),
        ));
        bs.push_attribute((
            "min_area",
            self.minimum_area.to_file_value()?.to_string().as_str(),
        ));
        if self.is_rotatable {
            bs.push_attribute(("rotatable", "true"));
        }
        bs.push_attribute(("patterns", self.patterns.len().to_string().as_str()));
        writer.write_event(Event::Start(bs))?;

        for pattern in &self.patterns {
            pattern.write(writer, color_set)?;
        }

        writer.write_event(Event::End(BytesEnd::new("area_symbol")))?;

        Ok(())
    }
}
