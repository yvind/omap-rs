//! Line symbols and their borders.

use std::str::FromStr;

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::Code;
use crate::colors::ColorSet;
use crate::symbols::{
    BorderDash, BorderStyle, CapStyle, DashStyle, DashSymbol, JoinStyle, LineSymbol,
    LineSymbolBorder, MidSymbol, MidSymbolPlacement, OuterDashes, PointSymbol, SymbolCommon,
    SymbolKind,
};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr, color, length};
use crate::xml::tag::Tag;
use crate::xml::{Error, Result};

impl FromStr for CapStyle {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "0" => Ok(Self::Flat),
            "1" => Ok(Self::Round),
            "2" => Ok(Self::Square),
            "3" => Ok(Self::Pointed),
            _ => Err(Error::Malformed(format!("unknown line cap style {s:?}"))),
        }
    }
}

impl FromStr for JoinStyle {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "0" => Ok(Self::Bevel),
            "1" => Ok(Self::Miter),
            "2" => Ok(Self::Round),
            _ => Err(Error::Malformed(format!("unknown line join style {s:?}"))),
        }
    }
}

impl FromStr for MidSymbolPlacement {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "0" => Ok(Self::CenterOfDash),
            "1" => Ok(Self::CenterOfDashGroup),
            "2" => Ok(Self::CenterOfGap),
            _ => Err(Error::Malformed(format!(
                "unknown mid symbol placement {s:?}"
            ))),
        }
    }
}

impl LineSymbolBorder {
    fn parse(element: &BytesStart<'_>, colors: &FileColors) -> Result<Self> {
        let dashed = if attr(element, "dashed")?.unwrap_or(false) {
            Some(BorderDash {
                dash_length: length(element, "dash_length", 0)?,
                break_length: length(element, "break_length", 0)?,
            })
        } else {
            None
        };
        Ok(Self {
            color: color(element, "color", colors)?,
            width: length(element, "width", 0)?,
            shift: length(element, "shift", 0)?,
            dashed,
        })
    }

    fn write<W: std::io::Write>(&self, writer: &mut Writer<W>, color_set: &ColorSet) -> Result<()> {
        let mut tag = Tag::new("border")
            .attr("color", self.color.to_index(color_set))
            .length("width", self.width)?
            .length("shift", self.shift)?;
        if let Some(dash) = &self.dashed {
            tag = tag
                .attr("dashed", true)
                .length("break_length", dash.break_length)?
                .length("dash_length", dash.dash_length)?;
        }
        tag.empty(writer)
    }
}

impl MidSymbol {
    /// `symbol`, placed as the attributes of the `<line_symbol>` element say.
    fn parse(symbol: PointSymbol, line: &BytesStart<'_>) -> Result<Self> {
        Ok(Self {
            symbol,
            second: None,
            symbols_per_spot: attr(line, "mid_symbols_per_spot")?.unwrap_or(1),
            distance: length(line, "mid_symbol_distance", 0)?,
            minimum_count: attr(line, "minimum_mid_symbol_count")?.unwrap_or(0),
            minimum_count_when_closed: attr(line, "minimum_mid_symbol_count_when_closed")?
                .unwrap_or(0),
            show_at_least_one: attr(line, "show_at_least_one_symbol")?.unwrap_or(false),
            placement: attr(line, "mid_symbol_placement")?.unwrap_or_default(),
        })
    }
}

impl DashSymbol {
    /// `symbol`, placed as the attributes of the `<line_symbol>` element say.
    fn parse(symbol: PointSymbol, line: &BytesStart<'_>) -> Result<Self> {
        let suppress = attr(line, "suppress_dash_symbol_at_ends")?;
        Ok(Self {
            symbol,
            suppress_at_ends: suppress.unwrap_or(false),
            scale_at_corners: attr(line, "scale_dash_symbol")?.unwrap_or(true),
        })
    }
}

impl LineSymbol {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        colors: &FileColors,
        common: SymbolCommon,
    ) -> Result<Self> {
        let mut symbol = Self {
            common,
            ..Self::new(Code::default(), "")
        };
        // The settings of the mid and dash symbols come before them.
        let mut attributes = BytesStart::new("line_symbol");
        reader.children("symbol", |reader, name, element| {
            match name {
                "description" => symbol.common.description = reader.text()?,
                "line_symbol" => {
                    symbol.parse_attributes(element, colors)?;
                    attributes = element.to_owned();
                }
                "start_symbol" => {
                    symbol.start_symbol = PointSymbol::parse_in(reader, "start_symbol", colors)?;
                }
                "mid_symbol" => {
                    symbol.mid_symbol = PointSymbol::parse_in(reader, "mid_symbol", colors)?
                        .map(|mid| MidSymbol::parse(*mid, &attributes))
                        .transpose()?
                        .map(Box::new);
                }
                "end_symbol" => {
                    symbol.end_symbol = PointSymbol::parse_in(reader, "end_symbol", colors)?;
                }
                "dash_symbol" => {
                    symbol.dash_symbol = PointSymbol::parse_in(reader, "dash_symbol", colors)?
                        .map(|dash| DashSymbol::parse(*dash, &attributes))
                        .transpose()?
                        .map(Box::new);
                }
                "borders" => symbol.border = Self::parse_borders(reader, element, colors)?,
                "icon" => symbol.common.custom_icon = attr(element, "src")?,
                _ => (),
            }
            Ok(())
        })?;
        Ok(symbol)
    }

    /// Reads the attributes of the `<line_symbol>` element.
    fn parse_attributes(&mut self, e: &BytesStart<'_>, colors: &FileColors) -> Result<()> {
        let flag =
            |name: &str, default: bool| -> Result<bool> { Ok(attr(e, name)?.unwrap_or(default)) };

        self.color = color(e, "color", colors)?;
        self.line_width = length(e, "line_width", 0)?;
        self.minimum_length = length(e, "minimum_length", 0)?;
        self.join_style = attr(e, "join_style")?.unwrap_or_default();
        self.cap_style = attr(e, "cap_style")?.unwrap_or_default();
        self.start_offset = length(e, "start_offset", 0)?;
        self.end_offset = length(e, "end_offset", 0)?;

        self.is_dashed = flag("dashed", false)?;
        self.dash_style = DashStyle {
            dash_length: length(e, "dash_length", 4000)?,
            break_length: length(e, "break_length", 1000)?,
            dashes_in_group: attr(e, "dashes_in_group")?.unwrap_or(1),
            in_group_break_length: length(e, "in_group_break_length", 500)?,
            outer_dashes: if flag("half_outer_dashes", false)? {
                OuterDashes::Half
            } else {
                OuterDashes::Full
            },
        };
        self.segment_length = length(e, "segment_length", 4000)?;
        self.end_length = length(e, "end_length", 0)?;
        Ok(())
    }

    fn parse_borders<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
        colors: &FileColors,
    ) -> Result<Option<Box<BorderStyle>>> {
        let mut borders = Vec::new();
        reader.children("borders", |_, name, element| {
            if name == "border" {
                borders.push(LineSymbolBorder::parse(element, colors)?);
            }
            Ok(())
        })?;
        let are_different = attr(element, "borders_different")?.unwrap_or(false);
        let mut borders = borders.into_iter();
        Ok(match (borders.next(), borders.next()) {
            (Some(left), Some(right)) if are_different => {
                Some(Box::new(BorderStyle::AsymmetricBorder { left, right }))
            }
            (Some(both), _) => Some(Box::new(BorderStyle::SymmetricBorder { both })),
            _ => None,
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
        self.common.write(writer, SymbolKind::Line, None, |writer| {
            self.write_body(writer, color_set)
        })
    }

    pub(in crate::xml) fn write_body<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        color_set: &ColorSet,
    ) -> Result<()> {
        let start_offset = self.start_offset.to_file_value()?;
        let end_offset = self.end_offset.to_file_value()?;
        // For versions of Mapper before the two offsets, as Mapper does.
        let cap_length = (self.cap_style == CapStyle::Pointed)
            .then_some((start_offset + end_offset).div_ceil(2));
        // Also without a mid symbol: Mapper would place none of one added later,
        // as it takes a missing `mid_symbols_per_spot` for 0.
        let unused = MidSymbol::new(PointSymbol::new(Code::default(), ""));
        let mid = self.mid_symbol.as_deref().unwrap_or(&unused);
        let dash = self.dash_symbol.as_deref();
        let dashes = &self.dash_style;
        let placement =
            (mid.placement != MidSymbolPlacement::default()).then_some(mid.placement as u8);
        Tag::new("line_symbol")
            .attr("color", self.color.to_index(color_set))
            .length("line_width", self.line_width)?
            .length("minimum_length", self.minimum_length)?
            .attr("join_style", self.join_style as u8)
            .attr("cap_style", self.cap_style as u8)
            .optional("pointed_cap_length", cap_length)
            .attr("start_offset", start_offset)
            .attr("end_offset", end_offset)
            .flag("dashed", self.is_dashed)
            .length("segment_length", self.segment_length)?
            .length("end_length", self.end_length)?
            .flag("show_at_least_one_symbol", mid.show_at_least_one)
            .attr("minimum_mid_symbol_count", mid.minimum_count)
            .attr(
                "minimum_mid_symbol_count_when_closed",
                mid.minimum_count_when_closed,
            )
            .length("dash_length", dashes.dash_length)?
            .length("break_length", dashes.break_length)?
            .attr("dashes_in_group", dashes.dashes_in_group)
            .length("in_group_break_length", dashes.in_group_break_length)?
            .flag("half_outer_dashes", has_half_outer_dashes(dashes))
            .attr("mid_symbols_per_spot", mid.symbols_per_spot)
            .length("mid_symbol_distance", mid.distance)?
            .optional("mid_symbol_placement", placement)
            .flag(
                "suppress_dash_symbol_at_ends",
                dash.is_some_and(|dash| dash.suppress_at_ends),
            )
            .optional(
                "scale_dash_symbol",
                dash.is_some_and(|dash| !dash.scale_at_corners)
                    .then_some(false),
            )
            .content(writer, |writer| {
                if let Some(border) = &self.border {
                    let (left, right) = match border.as_ref() {
                        BorderStyle::SymmetricBorder { both } => (both, None),
                        BorderStyle::AsymmetricBorder { left, right } => (left, Some(right)),
                    };
                    Tag::new("borders")
                        .flag("borders_different", right.is_some())
                        .content(writer, |writer| {
                            left.write(writer, color_set)?;
                            right.map_or(Ok(()), |right| right.write(writer, color_set))
                        })?;
                }
                for (name, symbol) in [
                    ("start_symbol", self.start_symbol.as_deref()),
                    (
                        "mid_symbol",
                        self.mid_symbol.as_deref().map(|mid| &mid.symbol),
                    ),
                    ("end_symbol", self.end_symbol.as_deref()),
                    ("dash_symbol", dash.map(|dash| &dash.symbol)),
                ] {
                    if let Some(symbol) = symbol {
                        Tag::new(name).content(writer, |writer| symbol.write(writer, color_set))?;
                    }
                }
                Ok(())
            })
    }
}

/// Whether the outer dashes are written as half ones: if they are, or are
/// closer to it than to full ones.
fn has_half_outer_dashes(dashes: &DashStyle) -> bool {
    match dashes.outer_dashes {
        OuterDashes::Full => false,
        OuterDashes::Half => true,
        OuterDashes::Custom { length, .. } => {
            dashes.dashes_in_group == 1 && length.get() <= 0.75 * dashes.dash_length.get()
        }
    }
}
