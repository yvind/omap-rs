//! Line symbols and their borders.

use std::str::FromStr;

use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, Event};

use crate::Code;
use crate::colors::ColorSet;
use crate::symbols::{
    BorderDash, BorderStyle, CapStyle, DashStyle, DashSymbol, JoinStyle, LineSymbol,
    LineSymbolBorder, MidSymbol, MidSymbolPlacement, OuterDashes, PointSymbol, SymbolCommon,
    SymbolKind,
};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr, color, length};
use crate::xml::{Error, Result};

impl FromStr for CapStyle {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "0" => Ok(Self::Flat),
            "1" => Ok(Self::Round),
            "2" => Ok(Self::Square),
            "3" => Ok(Self::Pointed),
            _ => Err(Error::UnknownCapStyle),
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
            _ => Err(Error::UnknownJoinStyle),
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
            _ => Err(Error::UnknownMidSymbolPlacement),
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
        let mut bs = BytesStart::new("border").with_attributes([
            ("color", self.color.to_index(color_set).to_string().as_str()),
            ("width", self.width.to_file_value()?.to_string().as_str()),
            ("shift", self.shift.to_file_value()?.to_string().as_str()),
        ]);
        if let Some(border_dash) = &self.dashed {
            bs.push_attribute(("dashed", "true"));
            bs.push_attribute((
                "break_length",
                border_dash
                    .break_length
                    .to_file_value()?
                    .to_string()
                    .as_str(),
            ));
            bs.push_attribute((
                "dash_length",
                border_dash
                    .dash_length
                    .to_file_value()?
                    .to_string()
                    .as_str(),
            ));
        }
        writer.write_event(Event::Empty(bs))?;
        Ok(())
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
        self.common
            .write_open(writer, SymbolKind::Line.type_id(), None)?;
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
        let mut bs = BytesStart::new("line_symbol");
        let mut push = |name: &str, value: &dyn std::fmt::Display| {
            bs.push_attribute((name, value.to_string().as_str()));
        };
        push("color", &self.color.to_index(color_set));
        push("line_width", &self.line_width.to_file_value()?);
        push("minimum_length", &self.minimum_length.to_file_value()?);
        push("join_style", &(self.join_style as u8));
        push("cap_style", &(self.cap_style as u8));
        let start_offset = self.start_offset.to_file_value()?;
        let end_offset = self.end_offset.to_file_value()?;
        if self.cap_style == CapStyle::Pointed {
            // For versions of Mapper before the two offsets, as Mapper does.
            push(
                "pointed_cap_length",
                &(start_offset + end_offset).div_ceil(2),
            );
        }
        push("start_offset", &start_offset);
        push("end_offset", &end_offset);

        if self.is_dashed {
            push("dashed", &true);
        }
        push("segment_length", &self.segment_length.to_file_value()?);
        push("end_length", &self.end_length.to_file_value()?);

        // Also without a mid symbol: Mapper would place none of one added later,
        // as it takes a missing `mid_symbols_per_spot` for 0.
        let unused = MidSymbol::new(PointSymbol::new(Code::default(), ""));
        let mid = self.mid_symbol.as_deref().unwrap_or(&unused);
        if mid.show_at_least_one {
            push("show_at_least_one_symbol", &true);
        }
        push("minimum_mid_symbol_count", &mid.minimum_count);
        push(
            "minimum_mid_symbol_count_when_closed",
            &mid.minimum_count_when_closed,
        );

        let dashes = &self.dash_style;
        push("dash_length", &dashes.dash_length.to_file_value()?);
        push("break_length", &dashes.break_length.to_file_value()?);
        push("dashes_in_group", &dashes.dashes_in_group);
        push(
            "in_group_break_length",
            &dashes.in_group_break_length.to_file_value()?,
        );
        if has_half_outer_dashes(dashes) {
            push("half_outer_dashes", &true);
        }

        push("mid_symbols_per_spot", &mid.symbols_per_spot);
        push("mid_symbol_distance", &mid.distance.to_file_value()?);
        if mid.placement != MidSymbolPlacement::default() {
            push("mid_symbol_placement", &(mid.placement as u8));
        }
        if let Some(dash) = &self.dash_symbol {
            if dash.suppress_at_ends {
                push("suppress_dash_symbol_at_ends", &true);
            }
            if !dash.scale_at_corners {
                push("scale_dash_symbol", &false);
            }
        }
        writer.write_event(Event::Start(bs))?;

        if let Some(border) = &self.border {
            match border.as_ref() {
                BorderStyle::SymmetricBorder { both } => {
                    writer.write_event(Event::Start(BytesStart::new("borders")))?;
                    both.write(writer, color_set)?;
                    writer.write_event(Event::End(BytesEnd::new("borders")))?;
                }
                BorderStyle::AsymmetricBorder { left, right } => {
                    writer.write_event(Event::Start(
                        BytesStart::new("borders").with_attributes([("borders_different", "true")]),
                    ))?;
                    left.write(writer, color_set)?;
                    right.write(writer, color_set)?;
                    writer.write_event(Event::End(BytesEnd::new("borders")))?;
                }
            }
        }
        for (name, symbol) in [
            ("start_symbol", self.start_symbol.as_deref()),
            (
                "mid_symbol",
                self.mid_symbol.as_ref().map(|mid| &mid.symbol),
            ),
            ("end_symbol", self.end_symbol.as_deref()),
            (
                "dash_symbol",
                self.dash_symbol.as_ref().map(|dash| &dash.symbol),
            ),
        ] {
            if let Some(symbol) = symbol {
                writer.write_event(Event::Start(BytesStart::new(name)))?;
                symbol.write(writer, color_set)?;
                writer.write_event(Event::End(BytesEnd::new(name)))?;
            }
        }
        writer.write_event(Event::End(BytesEnd::new("line_symbol")))?;

        Ok(())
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
