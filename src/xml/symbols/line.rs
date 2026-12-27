//! Line symbols and their borders.

use std::str::FromStr;

use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::{Reader, Writer};

use crate::colors::{ColorSet, SymbolColor};
use crate::symbols::{
    BorderDash, BorderStyle, CapStyle, DashStyle, DashSymbol, JoinStyle, LineSymbol,
    LineSymbolBorder, MidSymbol, MidSymbolPlacement, OuterDashes, PointSymbol, SymbolCommon,
    SymbolKind,
};
use crate::xml::attrs::try_get_attr_raw;
use crate::xml::colors::FileColors;
use crate::xml::read_text;
use crate::xml::{Error, Result, Section};
use crate::{Code, NonNegativeF64};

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
    fn parse(element: &BytesStart<'_>, color_set: &FileColors) -> Result<Self> {
        let color_index = try_get_attr_raw(element, "color")?.unwrap_or(-1);
        let color = SymbolColor::from_index(color_index, color_set);
        let width =
            NonNegativeF64::from_file_value(try_get_attr_raw(element, "width")?.unwrap_or(0));
        let shift =
            NonNegativeF64::from_file_value(try_get_attr_raw(element, "shift")?.unwrap_or(0));
        let is_dashed = try_get_attr_raw(element, "dashed")?.unwrap_or(false);
        let dashed = if is_dashed {
            Some(BorderDash {
                dash_length: NonNegativeF64::from_file_value(
                    try_get_attr_raw(element, "dash_length")?.unwrap_or(0),
                ),
                break_length: NonNegativeF64::from_file_value(
                    try_get_attr_raw(element, "break_length")?.unwrap_or(0),
                ),
            })
        } else {
            None
        };
        Ok(Self {
            color,
            width,
            shift,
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
        let count = |name: &str, default: u16| -> Result<u16> {
            Ok(try_get_attr_raw(line, name)?.unwrap_or(default))
        };
        let distance = try_get_attr_raw(line, "mid_symbol_distance")?.unwrap_or(0);
        Ok(Self {
            symbol,
            second: None,
            symbols_per_spot: count("mid_symbols_per_spot", 1)?,
            distance: NonNegativeF64::from_file_value(distance),
            minimum_count: count("minimum_mid_symbol_count", 0)?,
            minimum_count_when_closed: count("minimum_mid_symbol_count_when_closed", 0)?,
            show_at_least_one: try_get_attr_raw(line, "show_at_least_one_symbol")?.unwrap_or(false),
            placement: try_get_attr_raw(line, "mid_symbol_placement")?.unwrap_or_default(),
        })
    }
}

impl DashSymbol {
    /// `symbol`, placed as the attributes of the `<line_symbol>` element say.
    fn parse(symbol: PointSymbol, line: &BytesStart<'_>) -> Result<Self> {
        let suppress = try_get_attr_raw(line, "suppress_dash_symbol_at_ends")?;
        Ok(Self {
            symbol,
            suppress_at_ends: suppress.unwrap_or(false),
            scale_at_corners: try_get_attr_raw(line, "scale_dash_symbol")?.unwrap_or(true),
        })
    }
}

impl LineSymbol {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        color_set: &FileColors,
        attributes: SymbolCommon,
    ) -> Result<Self> {
        let mut symbol = Self {
            common: attributes,
            ..Self::new(Code::default(), "")
        };
        // The settings of the mid and dash symbols come before them.
        let mut attributes = BytesStart::new("line_symbol");

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(e) => match e.local_name().as_ref() {
                    "description" => symbol.common.description = read_text(reader)?,
                    "line_symbol" => {
                        symbol.parse_attributes(&e, color_set)?;
                        attributes = e.into_owned();
                    }
                    "start_symbol" => {
                        symbol.start_symbol = Self::parse_sub_point_symbol(reader, color_set)?;
                    }
                    "mid_symbol" => {
                        symbol.mid_symbol = Self::parse_sub_point_symbol(reader, color_set)?
                            .map(|mid| MidSymbol::parse(*mid, &attributes))
                            .transpose()?
                            .map(Box::new);
                    }
                    "end_symbol" => {
                        symbol.end_symbol = Self::parse_sub_point_symbol(reader, color_set)?;
                    }
                    "dash_symbol" => {
                        symbol.dash_symbol = Self::parse_sub_point_symbol(reader, color_set)?
                            .map(|dash| DashSymbol::parse(*dash, &attributes))
                            .transpose()?
                            .map(Box::new);
                    }
                    "borders" => symbol.border = Self::parse_borders(reader, &e, color_set)?,
                    "icon" => symbol.common.custom_icon = try_get_attr_raw(&e, "src")?,
                    _ => {}
                },
                Event::End(e) if e.local_name().as_ref() == "symbol" => {
                    break;
                }
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::LineSymbol));
                }
                _ => {}
            }
        }
        Ok(symbol)
    }

    /// Reads the attributes of the `<line_symbol>` element.
    fn parse_attributes(&mut self, e: &BytesStart<'_>, color_set: &FileColors) -> Result<()> {
        let length = |name: &str, default: u32| -> Result<NonNegativeF64> {
            let value = try_get_attr_raw(e, name)?.unwrap_or(default);
            Ok(NonNegativeF64::from_file_value(value))
        };
        let flag = |name: &str, default: bool| -> Result<bool> {
            Ok(try_get_attr_raw(e, name)?.unwrap_or(default))
        };

        let color = try_get_attr_raw(e, "color")?.unwrap_or(-1);
        self.color = SymbolColor::from_index(color, color_set);
        self.line_width = length("line_width", 0)?;
        self.minimum_length = length("minimum_length", 0)?;
        self.join_style = try_get_attr_raw(e, "join_style")?.unwrap_or_default();
        self.cap_style = try_get_attr_raw(e, "cap_style")?.unwrap_or_default();
        self.start_offset = length("start_offset", 0)?;
        self.end_offset = length("end_offset", 0)?;

        self.is_dashed = flag("dashed", false)?;
        self.dash_style = DashStyle {
            dash_length: length("dash_length", 4000)?,
            break_length: length("break_length", 1000)?,
            dashes_in_group: try_get_attr_raw(e, "dashes_in_group")?.unwrap_or(1),
            in_group_break_length: length("in_group_break_length", 500)?,
            outer_dashes: if flag("half_outer_dashes", false)? {
                OuterDashes::Half
            } else {
                OuterDashes::Full
            },
        };
        self.segment_length = length("segment_length", 4000)?;
        self.end_length = length("end_length", 0)?;
        Ok(())
    }

    /// Parse a sub point symbol (start/mid/end/dash) wrapped in its container element
    fn parse_sub_point_symbol<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        color_set: &FileColors,
    ) -> Result<Option<Box<PointSymbol>>> {
        let mut buf = Vec::new();
        let mut result = None;
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(e) if e.local_name().as_ref() == "symbol" => {
                    let sub_common = SymbolCommon::parse(&e);
                    result = Some(Box::new(PointSymbol::parse(reader, color_set, sub_common)?));
                }
                Event::End(e) => match e.local_name().as_ref() {
                    "start_symbol" | "mid_symbol" | "end_symbol" | "dash_symbol" => break,
                    _ => (),
                },
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::PointSymbol));
                }
                _ => {}
            }
        }
        Ok(result)
    }

    /// Parse borders element
    fn parse_borders<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        element: &BytesStart<'_>,
        color_set: &FileColors,
    ) -> Result<Option<Box<BorderStyle>>> {
        let borders_different = try_get_attr_raw(element, "borders_different")?.unwrap_or(false);
        let mut left = None;
        let mut right = None;
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(e) if e.local_name().as_ref() == "border" => {
                    let b = LineSymbolBorder::parse(&e, color_set)?;
                    if left.is_none() {
                        left = Some(b);
                    } else {
                        right = Some(b);
                    }
                }
                Event::End(e) if e.local_name().as_ref() == "borders" => {
                    break;
                }
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::LineSymbol));
                }
                _ => {}
            }
        }
        Ok(match (left, right) {
            (Some(left), Some(right)) if borders_different => {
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
