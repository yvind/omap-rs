//! Text symbols.

use geo_types::Coord;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

use crate::colors::{ColorSet, SymbolColor};
use crate::symbols::{Framing, FramingMode, LineBelow, SymbolCommon, TextSymbol};
use crate::xml::attrs::{try_get_attr, try_get_attr_raw};
use crate::xml::colors::FileColors;
use crate::xml::read_text;
use crate::xml::units::{from_file_coords, from_file_value, to_file_coords, to_file_value};
use crate::xml::{Error, Result, Section};
use crate::{Code, NonNegativeF64};

impl TextSymbol {
    #[expect(
        clippy::too_many_lines,
        reason = "text-symbol parsing maps a large file-format record"
    )]
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        color_set: &FileColors,
        attributes: SymbolCommon,
    ) -> Result<Self> {
        let mut common = attributes;
        let mut icon_text = String::new();
        let mut is_rotatable = false;
        let mut font_family = String::from("Arial");
        let mut font_size = NonNegativeF64::clamped_from(4.0);
        let mut weight = Self::NORMAL;
        let mut italic = false;
        let mut underline = false;
        let mut color = SymbolColor::NoColor;
        let mut line_spacing = NonNegativeF64::one();
        let mut paragraph_spacing = 0.0;
        let mut character_spacing = 0.0;
        let mut kerning = true;
        let mut framing = None;
        let mut line_below = None;
        let mut custom_tabs = Vec::new();

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(e) => match e.local_name().as_ref() {
                    "description" => common.description = read_text(reader)?,
                    "text_symbol" => {
                        icon_text = try_get_attr(&e, "icon_text")?.unwrap_or_default();
                        is_rotatable = try_get_attr_raw(&e, "rotatable")?.unwrap_or(false);
                    }
                    "font" => {
                        font_family =
                            try_get_attr(&e, "family")?.unwrap_or_else(|| String::from("Arial"));
                        let fs = try_get_attr_raw(&e, "size")?.unwrap_or(4000);
                        font_size = NonNegativeF64::from_file_value(fs);
                        if try_get_attr_raw(&e, "bold")?.unwrap_or(false) {
                            weight = Self::BOLD;
                        }
                        italic = try_get_attr_raw(&e, "italic")?.unwrap_or(false);
                        underline = try_get_attr_raw(&e, "underline")?.unwrap_or(false);
                    }
                    "text" => {
                        let ci = try_get_attr_raw(&e, "color")?.unwrap_or(-1);
                        color = SymbolColor::from_index(ci, color_set);
                        let ls = try_get_attr_raw(&e, "line_spacing")?.unwrap_or(1.0);
                        line_spacing = NonNegativeF64::clamped_from(ls);
                        paragraph_spacing = from_file_value(
                            try_get_attr_raw(&e, "paragraph_spacing")?.unwrap_or(0),
                        );
                        character_spacing =
                            try_get_attr_raw(&e, "character_spacing")?.unwrap_or(0.0);
                        kerning = try_get_attr_raw(&e, "kerning")?.unwrap_or(false);
                    }
                    "framing" => {
                        let fc = try_get_attr_raw(&e, "color")?.unwrap_or(-1);
                        let framing_color = SymbolColor::from_index(fc, color_set);
                        let mode = try_get_attr_raw(&e, "mode")?.unwrap_or(0);
                        let mode = match mode {
                            1 => Some(FramingMode::Line),
                            2 => Some(FramingMode::Shadow),
                            _ => None,
                        };
                        let line_half_width = NonNegativeF64::from_file_value(
                            try_get_attr_raw(&e, "line_half_width")?.unwrap_or(0),
                        );
                        let shadow_offset = from_file_coords(Coord {
                            x: try_get_attr_raw(&e, "shadow_x_offset")?.unwrap_or(0),
                            y: try_get_attr_raw(&e, "shadow_y_offset")?.unwrap_or(0),
                        });
                        framing = mode.map(|mode| Framing {
                            mode,
                            color: framing_color,
                            line_half_width,
                            shadow_offset,
                            ..Framing::default()
                        });
                    }
                    "line_below" => {
                        let lc = try_get_attr_raw(&e, "color")?.unwrap_or(-1);
                        let lb_color = SymbolColor::from_index(lc, color_set);
                        let w = try_get_attr_raw(&e, "width")?.unwrap_or(0);
                        let d = try_get_attr_raw(&e, "distance")?.unwrap_or(0);
                        line_below = Some(LineBelow {
                            color: lb_color,
                            width: NonNegativeF64::from_file_value(w),
                            distance: NonNegativeF64::from_file_value(d),
                        });
                    }
                    "icon" => common.custom_icon = try_get_attr_raw(&e, "src")?,
                    "tabs" => {}
                    "tab" => {}
                    _ => {}
                },
                Event::Text(text) => {
                    if let Ok(v) = text.as_ref().parse() {
                        custom_tabs.push(NonNegativeF64::from_file_value(v));
                    }
                }
                Event::End(e) if e.local_name().as_ref() == "symbol" => {
                    break;
                }
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::TextSymbol));
                }
                _ => {}
            }
        }

        Ok(Self {
            common,
            font_family,
            icon_text,
            color,
            custom_tabs,
            line_below,
            line_spacing,
            character_spacing,
            font_size,
            paragraph_spacing,
            framing,
            is_rotatable,
            weight,
            italic,
            underline,
            kerning,
            ..Self::new(Code::default(), "")
        })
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
