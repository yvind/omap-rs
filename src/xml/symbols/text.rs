//! Text symbols.

use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};

use crate::colors::ColorSet;
use crate::symbols::{Framing, FramingMode, LineBelow, SymbolCommon, TextSymbol};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr, color, coord, length};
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
                        1 => Some(FramingMode::Line),
                        2 => Some(FramingMode::Shadow),
                        _ => None,
                    };
                    let framing = Framing {
                        color: color(element, "color", colors)?,
                        line_half_width: length(element, "line_half_width", 0)?,
                        shadow_offset: coord(element, "shadow_x_offset", "shadow_y_offset")?,
                        ..Framing::default()
                    };
                    symbol.framing = mode.map(|mode| Framing { mode, ..framing });
                }
                "line_below" => {
                    symbol.line_below = Some(LineBelow {
                        color: color(element, "color", colors)?,
                        width: length(element, "width", 0)?,
                        distance: length(element, "distance", 0)?,
                    });
                }
                "tab" => {
                    if let Ok(position) = reader.text()?.trim().parse() {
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

    /// Write the type-specific body, between the halves of the shared
    /// `<symbol>` frame written by [`Symbol::write`].
    pub(in crate::xml) fn write_body<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        color_set: &ColorSet,
    ) -> Result<()> {
        writer.write_event(Event::Start(
            BytesStart::new("text_symbol").with_attributes([
                ("icon_text", self.icon_text.as_str()),
                ("rotatable", self.is_rotatable.to_string().as_str()),
            ]),
        ))?;

        let mut font = BytesStart::new("font").with_attributes([
            ("family", self.font_family.as_str()),
            ("size", self.font_size.to_file_value()?.to_string().as_str()),
        ]);
        if self.is_bold() {
            font.push_attribute(("bold", "true"));
        }
        if self.italic {
            font.push_attribute(("italic", "true"));
        }
        if self.underline {
            font.push_attribute(("underline", "true"));
        }
        writer.write_event(Event::Empty(font))?;

        let ps_file = to_file_value(self.paragraph_spacing)?;
        let mut text = BytesStart::new("text").with_attributes([
            ("color", self.color.to_index(color_set).to_string().as_str()),
            ("line_spacing", self.line_spacing.get().to_string().as_str()),
            ("paragraph_spacing", ps_file.to_string().as_str()),
            (
                "character_spacing",
                self.character_spacing.to_string().as_str(),
            ),
        ]);
        if self.kerning {
            text.push_attribute(("kerning", "true"));
        }
        writer.write_event(Event::Empty(text))?;

        // Mapper has no rectangles.
        if let Some(framing) = &self.framing
            && framing.mode != FramingMode::Rectangle
        {
            let shadow = to_file_coords(framing.shadow_offset)?;
            writer.write_event(Event::Empty(
                BytesStart::new("framing").with_attributes([
                    (
                        "color",
                        framing.color.to_index(color_set).to_string().as_str(),
                    ),
                    ("mode", (framing.mode as u8).to_string().as_str()),
                    (
                        "line_half_width",
                        framing
                            .line_half_width
                            .to_file_value()?
                            .to_string()
                            .as_str(),
                    ),
                    ("shadow_x_offset", shadow.x.to_string().as_str()),
                    ("shadow_y_offset", shadow.y.to_string().as_str()),
                ]),
            ))?;
        }

        if let Some(lb) = &self.line_below {
            writer.write_event(Event::Empty(BytesStart::new("line_below").with_attributes(
                [
                    ("color", lb.color.to_index(color_set).to_string().as_str()),
                    ("width", lb.width.to_file_value()?.to_string().as_str()),
                    (
                        "distance",
                        lb.distance.to_file_value()?.to_string().as_str(),
                    ),
                ],
            )))?;
        }

        if !self.custom_tabs.is_empty() {
            writer.write_event(Event::Start(
                BytesStart::new("tabs")
                    .with_attributes([("count", self.custom_tabs.len().to_string().as_str())]),
            ))?;
            for tab in &self.custom_tabs {
                writer.write_event(Event::Start(BytesStart::new("tab")))?;
                writer.write_event(Event::Text(BytesText::new(
                    &tab.to_file_value()?.to_string(),
                )))?;
                writer.write_event(Event::End(BytesEnd::new("tab")))?;
            }
            writer.write_event(Event::End(BytesEnd::new("tabs")))?;
        }

        writer.write_event(Event::End(BytesEnd::new("text_symbol")))?;

        Ok(())
    }
}
