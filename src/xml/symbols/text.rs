//! Text symbols.

use quick_xml::Writer;

use crate::colors::ColorSet;
use crate::symbols::{Framing, FramingMode, JoinStyle, LineBelow, SymbolCommon, TextSymbol};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr, color, coord, length, parse_text};
use crate::xml::tag::Tag;
use crate::xml::units::{from_file_value, to_file_coords, to_file_value};
use crate::xml::{Error, Result};
use crate::{Code, NonNegativeF64};

impl TextSymbol {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        colors: &FileColors,
        common: SymbolCommon,
    ) -> Result<Self> {
        let mut symbol = Self {
            common,
            ..Self::new(Code::default(), "")
        };
        reader.children("symbol", |reader, name, element| {
            let flag = |name| Ok::<_, Error>(attr(element, name)?.unwrap_or(false));
            match name {
                "description" => symbol.common.description = reader.text()?,
                "text_symbol" => {
                    symbol.icon_text = attr(element, "icon_text")?.unwrap_or_default();
                    symbol.is_rotatable = flag("rotatable")?;
                }
                "font" => {
                    if let Some(family) = attr(element, "family")? {
                        symbol.font_family = family;
                    }
                    symbol.font_size = length(element, "size", 4000)?;
                    if flag("bold")? {
                        symbol.weight = Self::BOLD;
                    }
                    symbol.italic = flag("italic")?;
                    symbol.underline = flag("underline")?;
                }
                "text" => {
                    symbol.color = color(element, "color", colors)?;
                    symbol.line_spacing =
                        NonNegativeF64::clamped_from(attr(element, "line_spacing")?.unwrap_or(1.));
                    symbol.paragraph_spacing =
                        from_file_value(attr(element, "paragraph_spacing")?.unwrap_or(0));
                    symbol.character_spacing = attr(element, "character_spacing")?.unwrap_or(0.);
                    symbol.kerning = flag("kerning")?;
                }
                "framing" => {
                    let mode = match attr(element, "mode")?.unwrap_or(0) {
                        1 => FramingMode::Line {
                            half_width: length(element, "line_half_width", 0)?,
                            join: JoinStyle::Miter,
                        },
                        2 => FramingMode::Shadow {
                            offset: coord(element, "shadow_x_offset", "shadow_y_offset")?,
                        },
                        _ => return Ok(()),
                    };
                    let color = color(element, "color", colors)?;
                    symbol.framing = Some(Framing { mode, color });
                }
                "line_below" => {
                    symbol.line_below = Some(LineBelow {
                        color: color(element, "color", colors)?,
                        width: length(element, "width", 0)?,
                        distance: length(element, "distance", 0)?,
                    });
                }
                "tab" => {
                    if let Ok(position) = parse_text(&reader.text()?, "tab") {
                        let position = NonNegativeF64::from_file_value(position);
                        symbol.custom_tabs.push(position);
                    }
                }
                "icon" => symbol.common.custom_icon = attr(element, "src")?,
                _ => (),
            }
            Ok(())
        })?;
        Ok(symbol)
    }

    pub(in crate::xml) fn write_body<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        color_set: &ColorSet,
    ) -> Result<()> {
        Tag::new("text_symbol")
            .attr("icon_text", &self.icon_text)
            .attr("rotatable", self.is_rotatable)
            .content(writer, |writer| {
                Tag::new("font")
                    .attr("family", &self.font_family)
                    .length("size", self.font_size)?
                    .flag("bold", self.is_bold())
                    .flag("italic", self.italic)
                    .flag("underline", self.underline)
                    .empty(writer)?;
                Tag::new("text")
                    .attr("color", self.color.to_index(color_set))
                    .attr("line_spacing", self.line_spacing.get())
                    .attr("paragraph_spacing", to_file_value(self.paragraph_spacing)?)
                    .attr("character_spacing", self.character_spacing)
                    .flag("kerning", self.kerning)
                    .empty(writer)?;
                if let Some(framing) = &self.framing {
                    let tag = Tag::new("framing").attr("color", framing.color.to_index(color_set));
                    match framing.mode {
                        FramingMode::Line { half_width, .. } => tag
                            .attr("mode", 1)
                            .length("line_half_width", half_width)?
                            .empty(writer)?,
                        FramingMode::Shadow { offset } => {
                            let offset = to_file_coords(offset)?;
                            tag.attr("mode", 2)
                                .attr("shadow_x_offset", offset.x)
                                .attr("shadow_y_offset", offset.y)
                                .empty(writer)?;
                        }
                        // Mapper has no rectangles.
                        FramingMode::Rectangle { .. } => (),
                    }
                }
                if let Some(line) = &self.line_below {
                    Tag::new("line_below")
                        .attr("color", line.color.to_index(color_set))
                        .length("width", line.width)?
                        .length("distance", line.distance)?
                        .empty(writer)?;
                }
                if !self.custom_tabs.is_empty() {
                    let tabs = Tag::new("tabs").attr("count", self.custom_tabs.len());
                    tabs.content(writer, |writer| {
                        for tab in &self.custom_tabs {
                            Tag::new("tab").text(writer, &tab.to_file_value()?.to_string())?;
                        }
                        Ok(())
                    })?;
                }
                Ok(())
            })
    }
}
