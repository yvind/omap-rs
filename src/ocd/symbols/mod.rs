//! Symbols: the symbol index and the structures it lists.
//!
//! The file names a symbol by its number, 1000 times the symbol code's first
//! two parts. Reading keeps those numbers beside the symbol set for objects
//! to look up. A symbol that refers to another by number (an area's border
//! line) is resolved once every symbol is read, as Mapper does.

mod area;
mod icon;
mod line;
mod point;
pub(super) mod raw;
mod rectangle;
mod text;
mod write;

use std::collections::HashMap;
use std::io::Cursor;

use binrw::{BinRead as _, binrw};

use crate::Code;
use crate::colors::SymbolColor;
use crate::objects::{HorizontalAlign, VerticalAlign};
use crate::ocd::Result;
use crate::ocd::colors::ColorNumbers;
use crate::ocd::file::{IndexEntry, OcdFile};
use crate::symbols::{CapStyle, Component, JoinStyle, Symbol, SymbolCommon, SymbolId, SymbolSet};
use crate::warning::{Issue, Warning, Warnings};
pub(super) use point::is_empty;
use raw::{BaseSymbol, SymbolType};
pub(super) use text::warn_about_alignment;
pub(super) use write::{WrittenSymbols, write_symbols};

/// A symbol index entry: the symbol's file position.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(super) struct SymbolIndexEntry {
    pub position: u32,
}

impl IndexEntry for SymbolIndexEntry {
    const SIZE: usize = 4;

    fn position(&self) -> u32 {
        self.position
    }

    fn set_position(&mut self, position: u32) {
        self.position = position;
    }
}

/// The largest symbol number a [`Code`] can hold.
const MAX_NUMBER: i32 = u16::MAX as i32 * 1000 + 999;

impl Code {
    /// The code for the symbol number `number` of an OCAD file.
    pub(super) fn from_ocad(number: i32) -> Self {
        let number = number.max(0);
        Self::new(
            u16::try_from(number / 1000).unwrap_or(u16::MAX),
            // Below 1000.
            (number % 1000) as u16,
            0,
        )
    }
}

/// The file's symbol numbers, the symbols they name, and what the file says
/// about a symbol that its objects need.
#[derive(Debug, Default)]
pub(super) struct SymbolNumbers {
    by_number: HashMap<i32, SymbolId>,
    /// How text objects of each text symbol are aligned.
    pub text_alignment: HashMap<SymbolId, (HorizontalAlign, VerticalAlign)>,
}

impl SymbolNumbers {
    /// The symbol `number` names, if the file defines it.
    pub(super) fn get(&self, number: i32) -> Option<SymbolId> {
        self.by_number.get(&number).copied()
    }
}

/// What reading the symbols needs to hand around.
pub(super) struct Reader<'a> {
    colors: &'a ColorNumbers,
    warnings: &'a mut Warnings,
}

impl Reader<'_> {
    /// The color the file numbers `number`.
    fn color(&mut self, number: u16) -> SymbolColor {
        self.colors.get(i32::from(number), self.warnings)
    }
}

/// A symbol as read, before references to other symbols are resolved.
struct ReadSymbol {
    symbol: Symbol,
    /// The number of the line symbol for the border of an area, or of the point
    /// symbol that frames a text.
    refers_to: Option<i32>,
    /// For a text symbol: how its objects are aligned.
    text_alignment: Option<(HorizontalAlign, VerticalAlign)>,
}

impl ReadSymbol {
    fn new(symbol: impl Into<Symbol>) -> Self {
        Self {
            symbol: symbol.into(),
            refers_to: None,
            text_alignment: None,
        }
    }
}

/// Read every symbol in `file`, in file order.
pub(super) fn read_symbols(
    file: &OcdFile,
    colors: &ColorNumbers,
    warnings: &mut Warnings,
) -> Result<(SymbolSet, SymbolNumbers)> {
    let entries: Vec<SymbolIndexEntry> = file.index(file.header().first_symbol_block, warnings)?;
    let mut reader = Reader { colors, warnings };
    let mut symbols = SymbolSet::new("");
    let mut numbers = SymbolNumbers::default();
    let mut references = Vec::new();
    for entry in entries {
        let mut cursor = Cursor::new(file.bytes_from(entry.position)?);
        let base = BaseSymbol::read_le(&mut cursor)?;
        let read = reader.read_symbol(&base, &mut cursor)?;
        file.count_read(usize::try_from(cursor.position()).unwrap_or(usize::MAX))?;
        let Some(read) = read else {
            continue;
        };
        let id = symbols.add_symbol(read.symbol);
        numbers.by_number.insert(base.number, id);
        if let Some(number) = read.refers_to {
            references.push((id, number));
        }
        if let Some(alignment) = read.text_alignment {
            numbers.text_alignment.insert(id, alignment);
        }
    }
    for (id, number) in references {
        if !resolve(&mut symbols, id, numbers.get(number)) {
            reader.warnings.add(Warning::UnknownSymbol(number));
        }
    }
    Ok((symbols, numbers))
}

impl Reader<'_> {
    fn read_symbol(
        &mut self,
        base: &BaseSymbol,
        cursor: &mut Cursor<&[u8]>,
    ) -> Result<Option<ReadSymbol>> {
        let common = SymbolCommon::from_ocad(base);
        if !(1..=MAX_NUMBER).contains(&base.number) {
            self.warnings
                .symbol(common.code, Issue::SymbolNumberOutOfRange);
        }
        let read = match base.symbol_type {
            SymbolType::Point => ReadSymbol::new(self.point_symbol(common, base, cursor)?),
            SymbolType::Line => ReadSymbol::new(self.line_symbol(common, cursor)?),
            SymbolType::Area => self.area_symbol(common, base, cursor)?,
            SymbolType::Text => self.text_symbol(common, base, cursor)?,
            SymbolType::LineText => self.line_text_symbol(common, base, cursor)?,
            SymbolType::Rectangle => ReadSymbol::new(self.rectangle_symbol(common, cursor)?),
            SymbolType::Unknown(symbol_type) => {
                self.warnings.add(Warning::UnsupportedSymbolType {
                    code: Code::from_ocad(base.number),
                    symbol_type,
                });
                return Ok(None);
            }
        };
        Ok(Some(read))
    }
}

impl SymbolCommon {
    /// The fields every symbol has.
    fn from_ocad(base: &BaseSymbol) -> Self {
        Self {
            name: base.name(),
            code: Code::from_ocad(base.number),
            description: String::new(),
            is_helper_symbol: false,
            is_hidden: base.status & BaseSymbol::HIDDEN != 0,
            is_protected: base.status & BaseSymbol::PROTECTED != 0,
            custom_icon: icon::to_custom(&base.icon),
        }
    }
}

/// The line style for bevel joins and flat caps, which others are read or
/// written as if they have to.
const BEVEL_FLAT: u16 = 0;

/// Line styles and the caps and joins they stand for. The ones that framing and
/// the lines in point symbols can have come first.
const LINE_STYLES: [(u16, CapStyle, JoinStyle); 6] = [
    (0, CapStyle::Flat, JoinStyle::Bevel),
    (1, CapStyle::Round, JoinStyle::Round),
    (4, CapStyle::Flat, JoinStyle::Miter),
    (2, CapStyle::Pointed, JoinStyle::Bevel),
    (3, CapStyle::Pointed, JoinStyle::Round),
    (6, CapStyle::Pointed, JoinStyle::Miter),
];

/// The first of [`LINE_STYLES`], without the pointed caps.
const PLAIN_LINE_STYLES: &[(u16, CapStyle, JoinStyle)] = LINE_STYLES.split_at(3).0;

/// The caps and joins of the one of `styles` numbered `number`.
fn read_line_style(
    styles: &[(u16, CapStyle, JoinStyle)],
    number: u16,
) -> Option<(CapStyle, JoinStyle)> {
    let style = styles.iter().find(|style| style.0 == number)?;
    Some((style.1, style.2))
}

/// The one of `styles` with these caps and joins. OCAD has no square caps and no
/// flat caps with round joins.
fn line_style(
    styles: &[(u16, CapStyle, JoinStyle)],
    cap: CapStyle,
    join: JoinStyle,
) -> Option<u16> {
    styles
        .iter()
        .find(|style| (style.1, style.2) == (cap, join))
        .map(|style| style.0)
}

/// Point the area or text symbol `id` at its border or frame, the symbol
/// `named`. Returns whether that is there and of the right kind.
fn resolve(symbols: &mut SymbolSet, id: SymbolId, named: Option<SymbolId>) -> bool {
    let named = named.and_then(|id| symbols.get(id));
    let line = named.and_then(|symbol| symbol.as_line_path());
    let point = named.and_then(|symbol| symbol.as_point());
    match symbols.get_mut(id) {
        Some(Symbol::CombinedArea(combined)) => {
            if let Some(border) = combined.components.get_mut(1) {
                *border = Component::Public(line.map(Into::into));
            }
            line.is_some()
        }
        Some(Symbol::Text(text)) => {
            text.framing_symbol = point;
            point.is_some()
        }
        _ => false,
    }
}
