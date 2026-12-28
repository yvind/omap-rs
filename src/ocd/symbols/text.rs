//! Text symbols, and line text symbols for text along a path.
//!
//! OCAD aligns text by symbol, the map model by object, so a text symbol's
//! alignment is kept beside it for its objects.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use binrw::BinRead as _;
use geo_types::Coord;

use super::icon::Picture;
use super::raw::{
    BaseSymbol, BasicText, Framing as FileFraming, FramingLineStyle,
    FramingMode as FileFramingMode, LineTextTail, PascalString, SymbolType, TextTail,
};
use super::write::{SymbolBytes, Writer};
use super::{ReadSymbol, Reader, SymbolNumbers};
use crate::colors::SymbolColor;
use crate::objects::{HorizontalAlign, MapObject, TextGeometry, TextObject, VerticalAlign};
use crate::ocd::Result;
use crate::ocd::units::{length, mm, to_units};
use crate::symbols::{
    Framing, FramingMode, JoinStyle, LineBelow, SymbolCommon, SymbolId, SymbolSet, TextMargins,
    TextSymbol,
};
use crate::warning::{Issue, Warnings};
use crate::{Code, NonNegativeF64, Omap};

/// Millimetres in a typographic point.
pub(super) const MM_PER_POINT: f64 = 25.4 / 72.;

impl Reader<'_> {
    pub(super) fn text_symbol(
        &mut self,
        common: SymbolCommon,
        base: &BaseSymbol,
        cursor: &mut Cursor<&[u8]>,
    ) -> Result<ReadSymbol> {
        let tail = TextTail::read_le(cursor)?;
        let (mut symbol, alignment) = self.basic_text(common, base, &tail.basic, &tail.framing);

        // The file's line spacing is a percentage of the font size.
        symbol.line_spacing = NonNegativeF64::clamped_from(f64::from(tail.line_spacing) / 100.);
        symbol.paragraph_spacing = mm(tail.paragraph_spacing);
        if tail.line_below_on != 0 {
            symbol.line_below = Some(LineBelow {
                color: if tail.line_below_width > 0 {
                    self.color(tail.line_below_color)
                } else {
                    SymbolColor::NoColor
                },
                width: length(tail.line_below_width),
                distance: length(tail.line_below_offset),
            });
        }
        let tab_count = usize::from(tail.tab_count).min(tail.tabs.len());
        symbol.custom_tabs = tail.tabs[..tab_count]
            .iter()
            .map(|&tab| length(tab))
            .collect();
        symbol.first_line_indent = length(tail.indent_first_line);
        symbol.other_lines_indent = length(tail.indent_other_lines);
        let mut read = ReadSymbol::new(symbol);
        if tail.framing.point_symbol_on != 0 {
            let number = i32::try_from(tail.framing.point_symbol_number);
            read.refers_to = Some(number.unwrap_or(i32::MAX));
        }
        read.text_alignment = Some(alignment);
        Ok(read)
    }

    /// A line text symbol: a text symbol for text along a path.
    pub(super) fn line_text_symbol(
        &mut self,
        common: SymbolCommon,
        base: &BaseSymbol,
        cursor: &mut Cursor<&[u8]>,
    ) -> Result<ReadSymbol> {
        let tail = LineTextTail::read_le(cursor)?;
        let (mut symbol, alignment) = self.basic_text(common, base, &tail.basic, &tail.framing);
        symbol.follows_path = true;
        let mut read = ReadSymbol::new(symbol);
        read.text_alignment = Some(alignment);
        Ok(read)
    }

    /// The part normal text and line text have in common, and the text alignment.
    fn basic_text(
        &mut self,
        common: SymbolCommon,
        base: &BaseSymbol,
        basic: &BasicText,
        framing: &FileFraming,
    ) -> (TextSymbol, (HorizontalAlign, VerticalAlign)) {
        let code = common.code;
        let mut symbol = TextSymbol::new(code, "");
        symbol.common = common;
        symbol.is_rotatable = base.flags & BaseSymbol::ROTATABLE != 0;
        symbol.font_family = basic.font_name.text();
        symbol.color = self.color(basic.color);
        symbol.font_size =
            NonNegativeF64::clamped_from(f64::from(basic.font_size) / 10. * MM_PER_POINT);
        symbol.weight = basic.weight;
        symbol.italic = basic.italic != 0;
        symbol.underline = false;
        symbol.kerning = false;
        symbol.character_spacing = f64::from(basic.character_spacing) / 100.;
        symbol.word_spacing = NonNegativeF64::clamped_from(f64::from(basic.word_spacing) / 100.);

        let horizontal = match basic.alignment & BasicText::HORIZONTAL_MASK {
            BasicText::LEFT => HorizontalAlign::Left,
            BasicText::RIGHT => HorizontalAlign::Right,
            BasicText::CENTER => HorizontalAlign::HCenter,
            // All that is left of the two bits.
            _ => HorizontalAlign::Justified,
        };
        let vertical = match basic.alignment & BasicText::VERTICAL_MASK {
            BasicText::TOP => VerticalAlign::Top,
            BasicText::MIDDLE => VerticalAlign::VCenter,
            BasicText::BOTTOM => VerticalAlign::Baseline,
            _ => {
                self.warnings.symbol(code, Issue::UnknownTextAlignment);
                VerticalAlign::Baseline
            }
        };
        symbol.framing = self.framing(code, framing);
        (symbol, (horizontal, vertical))
    }

    fn framing(&mut self, code: Code, framing: &FileFraming) -> Option<Framing> {
        let mode = match framing.mode {
            FileFramingMode::Off => return None,
            FileFramingMode::Shadow => FramingMode::Shadow {
                offset: Coord {
                    x: mm(framing.offset_x),
                    y: mm(framing.offset_y),
                },
            },
            FileFramingMode::Line => FramingMode::Line {
                half_width: length(framing.line_width),
                join: match framing.line_style {
                    FramingLineStyle::Default | FramingLineStyle::Miter => JoinStyle::Miter,
                    FramingLineStyle::Round => JoinStyle::Round,
                    FramingLineStyle::Bevel => JoinStyle::Bevel,
                    FramingLineStyle::Unknown(_) => {
                        self.warnings.symbol(code, Issue::UnknownFramingJoin);
                        JoinStyle::Miter
                    }
                },
            },
            FileFramingMode::Rectangle => FramingMode::Rectangle {
                margins: TextMargins {
                    left: length(framing.border_left),
                    bottom: length(framing.border_bottom),
                    right: length(framing.border_right),
                    top: length(framing.border_top),
                },
            },
            FileFramingMode::Unknown(_) => {
                self.warnings.symbol(code, Issue::UnknownTextFraming);
                return None;
            }
        };
        Some(Framing {
            mode,
            color: self.color(framing.color),
        })
    }
}

/// How text is aligned in a symbol that no object says it for.
const UNUSED_ALIGNMENT: (HorizontalAlign, VerticalAlign) =
    (HorizontalAlign::HCenter, VerticalAlign::Baseline);

/// Report the text symbols whose alignment is lost, as none of `objects` has them.
pub(crate) fn warn_about_alignment(
    symbols: &SymbolSet,
    numbers: &SymbolNumbers,
    objects: &[MapObject],
    warnings: &mut Warnings,
) {
    let used: HashSet<SymbolId> = objects.iter().filter_map(MapObject::symbol).collect();
    for symbol in symbols.iter() {
        let alignment = numbers.text_alignment.get(&symbol.id());
        if alignment.is_some_and(|alignment| *alignment != UNUSED_ALIGNMENT)
            && !used.contains(&symbol.id())
        {
            warnings.symbol(symbol.common().code, Issue::UnusedTextAlignment);
        }
    }
}

/// What OCAD keeps in a text symbol and the map in its objects. A text symbol is
/// written once for each variant its objects need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TextVariant {
    horizontal: HorizontalAlign,
    /// `None` for box text, whose vertical alignment the file does not keep.
    vertical: Option<VerticalAlign>,
    along_path: bool,
}

impl TextVariant {
    /// The variant `text` needs.
    pub(super) fn of(text: &TextObject) -> Self {
        Self {
            horizontal: text.h_align,
            vertical: match &text.geometry {
                TextGeometry::SingleAnchor(_) | TextGeometry::Path(_) => Some(text.v_align),
                TextGeometry::WrapBox(_) => None,
            },
            along_path: matches!(text.geometry, TextGeometry::Path(_)),
        }
    }

    /// Whether an object that needs `needed` can use this one.
    pub(super) fn suits(self, needed: Self) -> bool {
        self.horizontal == needed.horizontal
            && self.along_path == needed.along_path
            && (needed.vertical.is_none() || needed.vertical == self.vertical)
    }
}

/// The variants the text objects of each text symbol need, most needed first.
pub(super) fn text_variants(map: &Omap) -> HashMap<SymbolId, Vec<TextVariant>> {
    let mut counts: HashMap<SymbolId, Vec<(TextVariant, usize)>> = HashMap::new();
    for object in map.iter_all_objects() {
        let MapObject::Text(text) = object else {
            continue;
        };
        let Some(symbol) = text.symbol else {
            continue;
        };
        let key = TextVariant::of(text);
        let symbol_counts = counts.entry(symbol.into()).or_default();
        match symbol_counts.iter_mut().find(|(k, _)| *k == key) {
            Some((_, count)) => *count += 1,
            None => symbol_counts.push((key, 1)),
        }
    }
    counts
        .into_iter()
        .map(|(symbol, mut keys)| {
            keys.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
            (symbol, keys.into_iter().map(|(key, _)| key).collect())
        })
        .collect()
}

/// A font size in millimetres as the file has it.
pub(super) fn tenths_of_point(mm: NonNegativeF64) -> f64 {
    mm.get() / MM_PER_POINT * 10.
}

impl Writer<'_> {
    /// One OCAD text symbol per variant `variants` lists; the most
    /// used gets the symbol's own number.
    pub(super) fn text_symbol(
        &mut self,
        number: i32,
        common: &SymbolCommon,
        text: &TextSymbol,
        variants: &[TextVariant],
    ) -> Result<Vec<(TextVariant, usize)>> {
        let mut resolved: Vec<TextVariant> = Vec::new();
        for &needed in variants {
            if !resolved.iter().any(|variant| variant.suits(needed)) {
                resolved.push(TextVariant {
                    vertical: needed.vertical.or(Some(VerticalAlign::Baseline)),
                    ..needed
                });
            }
        }
        if resolved.is_empty() {
            let (horizontal, vertical) = UNUSED_ALIGNMENT;
            resolved.push(TextVariant {
                horizontal,
                vertical: Some(vertical),
                along_path: text.follows_path,
            });
        }
        let mut written = Vec::new();
        for (index, variant) in resolved.into_iter().enumerate() {
            let variant_number = if index == 0 {
                number
            } else {
                self.numbers.claim(number)
            };
            let item = if variant.along_path {
                self.line_text_symbol(variant_number, common, text, variant)?
            } else {
                self.ordinary_text_symbol(variant_number, common, text, variant)?
            };
            written.push((variant, item));
        }
        Ok(written)
    }

    /// Report what no OCAD text symbol has.
    fn text_issues(&mut self, code: Code, text: &TextSymbol) {
        if text.underline {
            self.warnings.symbol(code, Issue::Underline);
        }
        if text.kerning {
            self.warnings.symbol(code, Issue::Kerning);
        }
        if PascalString::<31>::new(&text.font_family).text() != text.font_family {
            self.warnings.symbol(code, Issue::LongFontName);
        }
    }

    /// What ordinary text and line text have in common: font, color and
    /// alignment.
    fn basic_text(
        &mut self,
        bytes: &mut SymbolBytes,
        text: &TextSymbol,
        variant: TextVariant,
    ) -> BasicText {
        let code = bytes.code;
        if text.is_rotatable {
            bytes.base.flags |= BaseSymbol::ROTATABLE;
        }
        self.text_issues(code, text);
        let vertical = variant.vertical.unwrap_or(VerticalAlign::Baseline);
        let horizontal = match variant.horizontal {
            HorizontalAlign::Left => BasicText::LEFT,
            HorizontalAlign::HCenter => BasicText::CENTER,
            HorizontalAlign::Right => BasicText::RIGHT,
            HorizontalAlign::Justified
                if variant.along_path
                    || matches!(vertical, VerticalAlign::Baseline | VerticalAlign::Bottom) =>
            {
                BasicText::JUSTIFIED
            }
            HorizontalAlign::Justified => {
                self.warnings.symbol(code, Issue::JustifiedTextAlignment);
                BasicText::LEFT
            }
        };
        let vertical = match vertical {
            VerticalAlign::Top => BasicText::TOP,
            VerticalAlign::VCenter => BasicText::MIDDLE,
            VerticalAlign::Baseline => BasicText::BOTTOM,
            VerticalAlign::Bottom => {
                self.warnings.symbol(code, Issue::BottomAlignedText);
                BasicText::BOTTOM
            }
        };
        // OCAD text always has a color: one the file defines.
        let color = if let Some(color) = self.color(bytes, text.color) {
            color
        } else {
            self.warnings.symbol(code, Issue::ColorlessText);
            self.color(bytes, SymbolColor::RegistrationBlack)
                .unwrap_or_default()
        };
        BasicText {
            font_name: PascalString::new(&text.font_family),
            color,
            font_size: bytes.fit_u16(tenths_of_point(text.font_size)),
            weight: text.weight,
            italic: u8::from(text.italic),
            character_spacing: bytes.fit_i16(text.character_spacing * 100.),
            word_spacing: bytes.fit_u16(text.word_spacing.get() * 100.),
            alignment: horizontal | vertical,
            ..BasicText::default()
        }
    }

    /// An OCAD line text symbol. It has no line below, and cannot be framed by a
    /// rectangle or a point symbol.
    fn line_text_symbol(
        &mut self,
        number: i32,
        common: &SymbolCommon,
        text: &TextSymbol,
        variant: TextVariant,
    ) -> Result<usize> {
        let code = common.code;
        let mut bytes = self.start(number, SymbolType::LineText, common);
        let basic = self.basic_text(&mut bytes, text, variant);
        let mut plain = text.clone();
        if plain
            .framing
            .take_if(|framing| matches!(framing.mode, FramingMode::Rectangle { .. }))
            .is_some()
            || plain.framing_symbol.take().is_some()
        {
            self.warnings.symbol(code, Issue::FramingAlongPath);
        }
        if plain.line_below.is_some() {
            self.warnings.symbol(code, Issue::LineBelowAlongPath);
        }
        let framing = self.text_framing(&mut bytes, &plain);
        let picture = Picture::letter(basic.color);
        bytes.append(&LineTextTail { basic, framing })?;
        self.finish(bytes, 0, picture)
    }

    /// An OCAD symbol for ordinary text.
    fn ordinary_text_symbol(
        &mut self,
        number: i32,
        common: &SymbolCommon,
        text: &TextSymbol,
        variant: TextVariant,
    ) -> Result<usize> {
        let code = common.code;
        let mut bytes = self.start(number, SymbolType::Text, common);
        let mut tail = TextTail {
            basic: self.basic_text(&mut bytes, text, variant),
            line_spacing: bytes.fit_u16(text.line_spacing.get() * 100.),
            paragraph_spacing: bytes.units_i16(text.paragraph_spacing),
            indent_first_line: bytes.units_u16(text.first_line_indent.get()),
            indent_other_lines: bytes.units_u16(text.other_lines_indent.get()),
            ..TextTail::default()
        };
        if let Some(below) = &text.line_below
            && let Some(color) = self.color(&mut bytes, below.color)
        {
            tail.line_below_on = 1;
            tail.line_below_color = color;
            tail.line_below_width = bytes.units_u16(below.width.get());
            tail.line_below_offset = bytes.units_u16(below.distance.get());
        }
        if text.custom_tabs.len() > tail.tabs.len() {
            self.warnings.symbol(code, Issue::MoreThan32Tabs);
        }
        for (slot, tab) in tail.tabs.iter_mut().zip(&text.custom_tabs) {
            *slot = to_units(tab.get()) as i32;
            tail.tab_count += 1;
        }
        tail.framing = self.text_framing(&mut bytes, text);
        bytes.append(&tail)?;
        self.finish(bytes, 0, Picture::letter(tail.basic.color))
    }

    /// How `text` is framed.
    fn text_framing(&self, bytes: &mut SymbolBytes, text: &TextSymbol) -> FileFraming {
        let mut written = FileFraming::default();
        // Framing in no color draws nothing, as no framing does.
        if let Some(framing) = &text.framing
            && let Some(color) = self.color(bytes, framing.color)
        {
            written.color = color;
            match framing.mode {
                FramingMode::Shadow { offset } => {
                    written.mode = FileFramingMode::Shadow;
                    written.offset_x = bytes.units_i16(offset.x);
                    written.offset_y = bytes.units_i16(offset.y);
                }
                FramingMode::Line { half_width, join } => {
                    written.mode = FileFramingMode::Line;
                    written.line_style = match join {
                        JoinStyle::Round => FramingLineStyle::Round,
                        // As Mapper draws framing and writes it.
                        JoinStyle::Miter => FramingLineStyle::Miter,
                        JoinStyle::Bevel => FramingLineStyle::Bevel,
                    };
                    written.line_width = bytes.units_u16(half_width.get());
                }
                FramingMode::Rectangle { margins } => {
                    written.mode = FileFramingMode::Rectangle;
                    written.border_left = bytes.units_u16(margins.left.get());
                    written.border_bottom = bytes.units_u16(margins.bottom.get());
                    written.border_right = bytes.units_u16(margins.right.get());
                    written.border_top = bytes.units_u16(margins.top.get());
                }
            }
        }
        if let Some(number) = text
            .framing_symbol
            .and_then(|id| self.own_number.get(&id.into()))
        {
            written.point_symbol_on = 1;
            written.point_symbol_number = number.unsigned_abs();
        }
        written
    }
}
