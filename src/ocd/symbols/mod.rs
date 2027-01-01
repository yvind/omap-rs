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
use crate::symbols::{
    AreaOrLineSymbol, CapStyle, Component, JoinStyle, PathSymbolId, Symbol, SymbolCommon, SymbolId,
    SymbolSet,
};
use crate::warning::{Issue, Warning, Warnings};
pub(super) use point::is_empty;
use raw::{BaseSymbol, LineStyle, SymbolType};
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
        let id = symbols.add(read.symbol);
        numbers.by_number.insert(base.number, id);
        if let Some(number) = read.refers_to {
            references.push((id, number));
        }
        if let Some(alignment) = read.text_alignment {
            numbers.text_alignment.insert(id, alignment);
        }
    }
    for (id, number) in references {
        let named = numbers.get(number);
        if !resolve(&mut symbols, id, named) {
            reader.warnings.add(Warning::UnknownSymbol(number));
        } else if let Some(Symbol::CombinedLine(_)) = named.and_then(|id| symbols.get(id))
            && let Some(symbol) = symbols.get(id)
        {
            let code = symbol.code();
            reader.warnings.symbol(code, Issue::CombinedInCombined);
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

impl LineStyle {
    /// The style with these caps and joins. OCAD has no square caps and no flat caps
    /// with round joins.
    fn new(cap: CapStyle, join: JoinStyle) -> Option<Self> {
        match (cap, join) {
            (CapStyle::Flat, JoinStyle::Bevel) => Some(Self::FlatBevel),
            (CapStyle::Round, JoinStyle::Round) => Some(Self::RoundRound),
            (CapStyle::Pointed, JoinStyle::Bevel) => Some(Self::PointedBevel),
            (CapStyle::Pointed, JoinStyle::Round) => Some(Self::PointedRound),
            (CapStyle::Flat, JoinStyle::Miter) => Some(Self::FlatMiter),
            (CapStyle::Pointed, JoinStyle::Miter) => Some(Self::PointedMiter),
            _ => None,
        }
    }

    /// As [`Self::new`], for framing and the lines in point symbols, which cannot have
    /// pointed caps.
    fn unpointed(cap: CapStyle, join: JoinStyle) -> Option<Self> {
        Self::new(cap, join).filter(|_| cap != CapStyle::Pointed)
    }

    /// Its caps and joins, or `None` if the style is unknown.
    fn caps_and_joins(self) -> Option<(CapStyle, JoinStyle)> {
        match self {
            Self::FlatBevel => Some((CapStyle::Flat, JoinStyle::Bevel)),
            Self::RoundRound => Some((CapStyle::Round, JoinStyle::Round)),
            Self::PointedBevel => Some((CapStyle::Pointed, JoinStyle::Bevel)),
            Self::PointedRound => Some((CapStyle::Pointed, JoinStyle::Round)),
            Self::FlatMiter => Some((CapStyle::Flat, JoinStyle::Miter)),
            Self::PointedMiter => Some((CapStyle::Pointed, JoinStyle::Miter)),
            Self::Unknown(_) => None,
        }
    }

    /// As [`Self::caps_and_joins`], but `None` for pointed caps too.
    fn unpointed_caps_and_joins(self) -> Option<(CapStyle, JoinStyle)> {
        self.caps_and_joins()
            .filter(|(cap, _)| *cap != CapStyle::Pointed)
    }
}

/// The parts of a combined area that `id`, the symbol of its border, makes. `None` if it
/// is not a line.
fn border_parts(
    symbols: &SymbolSet,
    id: SymbolId,
) -> Option<Vec<Component<PathSymbolId, AreaOrLineSymbol>>> {
    match symbols.get(id)? {
        Symbol::Line(_) => Some(vec![Component::Public(symbols.narrow(id))]),
        Symbol::CombinedLine(combined) => {
            let parts = combined.components.iter().map(|part| match part {
                Component::Public(id) => Component::Public(id.map(Into::into)),
                Component::Private(line) => Component::Private(line.clone().into()),
            });
            Some(parts.collect())
        }
        _ => None,
    }
}

/// Point the area or text symbol `id` at its border or frame, the symbol
/// `named`. Returns whether that is there and of the right kind. A border that is a
/// combined symbol gives the area its parts.
fn resolve(symbols: &mut SymbolSet, id: SymbolId, named: Option<SymbolId>) -> bool {
    let border = named.and_then(|id| border_parts(symbols, id));
    let point = named.and_then(|id| symbols.narrow(id));
    match symbols.get_mut(id) {
        Some(Symbol::CombinedArea(combined)) => {
            let Some(border) = border else {
                return false;
            };
            combined.components.truncate(1);
            combined.components.extend(border);
            true
        }
        Some(Symbol::Text(text)) => {
            text.framing_symbol = point;
            point.is_some()
        }
        _ => false,
    }
}
