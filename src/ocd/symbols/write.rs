//! Writing symbols, the inverse of reading them. How one symbol of each kind is
//! written is beside how it is read.
//!
//! Each symbol gets the number its code makes, or the next free one if
//! another symbol has it. A combined symbol is written as one OCAD symbol
//! when it has the shape reading gives one (an area with a border line, a
//! line with a framing and a double line). Any other combined symbol is
//! broken down, as Mapper does: each part becomes an OCAD symbol of its own,
//! and every object of the combined symbol is written once per part. Text is
//! aligned by symbol in OCAD, so a text symbol is written once for each
//! alignment its objects use.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use binrw::BinWrite;

use super::SymbolIndexEntry;
use super::icon::{Icon, Picture};
use super::raw::{BaseSymbol, SymbolType};
use super::text::{TextVariant, text_variants};
use crate::colors::SymbolColor;
use crate::objects::TextObject;
use crate::ocd::colors::ColorWriter;
use crate::ocd::units::to_units;
use crate::ocd::{Error, Result};
use crate::symbols::{
    AreaOrLineSymbol, AreaSymbol, BorderStyle, CapStyle, CombinedAreaSymbol, CombinedLineSymbol,
    Component, LineSymbol, LineSymbolBorder, Symbol, SymbolCommon, SymbolId, SymbolSet,
};
use crate::warning::{Issue, Warnings};
use crate::{Code, Omap};

/// The symbols as written, and which of them objects are written under.
#[derive(Debug, Default)]
pub(crate) struct WrittenSymbols {
    pub items: Vec<(SymbolIndexEntry, Vec<u8>)>,
    /// What each of the items starts with.
    bases: Vec<BaseSymbol>,
    /// What draws the objects of each symbol but text symbols: one part, or
    /// each part of a combined symbol broken down.
    parts: HashMap<SymbolId, Vec<WrittenPart>>,
    /// For each text symbol, the item of each variant.
    text_variants: HashMap<SymbolId, Vec<(TextVariant, usize)>>,
}

#[derive(Debug, Clone, Copy)]
enum WrittenPart {
    Item(usize),
    /// Whatever draws the objects of another symbol.
    Symbol(SymbolId),
}

impl WrittenSymbols {
    /// The symbols that objects of `symbol` are written under, each once.
    pub(crate) fn of(&self, symbol: SymbolId) -> Vec<&BaseSymbol> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut pending = vec![WrittenPart::Symbol(symbol)];
        while let Some(part) = pending.pop() {
            match part {
                WrittenPart::Item(index) => found.push(&self.bases[index]),
                WrittenPart::Symbol(id) => {
                    if seen.insert(id) {
                        pending.extend(self.parts.get(&id).into_iter().flatten().rev());
                    }
                }
            }
        }
        found
    }

    /// The symbol that `text`, an object of `symbol`, is written under.
    pub(crate) fn of_text(&self, symbol: SymbolId, text: &TextObject) -> Option<&BaseSymbol> {
        let variants = self.text_variants.get(&symbol)?;
        let needed = TextVariant::of(text);
        variants
            .iter()
            .find(|(variant, _)| variant.suits(needed))
            .or_else(|| variants.first())
            .map(|&(_, index)| &self.bases[index])
    }
}

/// The number the file gives the symbol with `code`: its first two parts,
/// as Mapper writes them. 0 is not a valid number.
fn number_of(code: Code) -> i32 {
    let number = i32::from(code.major) * 1000 + i32::from(code.minor % 1000);
    number.max(1)
}

/// The UTF-16 units of a symbol name the file holds, leaving room for its
/// terminating zero.
const NAME_UNITS: usize = 63;

/// Numbers already given.
#[derive(Default)]
pub(super) struct Numbers {
    given: HashSet<i32>,
    /// Where to look for the next free number, by the number wanted.
    next: HashMap<i32, i32>,
}

impl Numbers {
    /// `preferred`, or the next free number after it.
    pub(super) fn claim(&mut self, preferred: i32) -> i32 {
        let next = self.next.entry(preferred).or_insert(preferred);
        while !self.given.insert(*next) {
            *next = next.saturating_add(1);
        }
        *next
    }
}

/// The lines one OCAD line symbol draws.
#[derive(Clone, Copy, Default)]
pub(super) struct LineParts<'a> {
    pub(super) main: Option<&'a LineSymbol>,
    pub(super) framing: Option<&'a LineSymbol>,
    pub(super) double: Option<&'a LineSymbol>,
}

/// A part of a combined symbol.
#[derive(PartialEq)]
enum Part<'a> {
    Public(SymbolId),
    Line(&'a LineSymbol),
    Area(&'a AreaSymbol),
}

/// Number every symbol by its code, as Mapper does: a symbol whose number
/// an earlier one has gets the next free number.
fn number_symbols(
    symbols: &SymbolSet,
    warnings: &mut Warnings,
) -> (Numbers, HashMap<SymbolId, i32>) {
    let mut numbers = Numbers::default();
    let mut own_number = HashMap::new();
    let mut renumbered = Vec::new();
    for entry in symbols {
        let code = entry.common().code;
        let preferred = number_of(code);
        if numbers.given.insert(preferred) {
            own_number.insert(entry.id(), preferred);
        } else {
            renumbered.push((entry.id(), code));
        }
        if entry.common().name.encode_utf16().count() > NAME_UNITS {
            warnings.symbol(code, Issue::LongSymbolName);
        }
        if (code.major, code.minor) == (0, 0) {
            warnings.symbol(code, Issue::SymbolNumberZero);
        }
        if code.patch != 0 || code.minor >= 1000 {
            warnings.symbol(code, Issue::LongSymbolCode);
        }
    }
    for (id, code) in renumbered {
        own_number.insert(id, numbers.claim(number_of(code)));
        warnings.symbol(code, Issue::SameSymbolNumber);
    }
    (numbers, own_number)
}

/// Write every symbol of `map`, asking `colors` for the colors they use.
pub(crate) fn write_symbols(
    map: &Omap,
    colors: &ColorWriter,
    warnings: &mut Warnings,
) -> Result<WrittenSymbols> {
    let symbols = &map.symbol_set;
    let (numbers, own_number) = number_symbols(symbols, warnings);

    let variants = text_variants(map);
    let mut writer = Writer {
        colors,
        rgb: colors.rgb(&map.color_set),
        warnings,
        written: WrittenSymbols::default(),
        numbers,
        own_number,
    };
    for entry in symbols {
        let id = entry.id();
        let number = writer.own_number[&id];
        let common = entry.common();
        if !common.description.is_empty() {
            writer.warnings.map(Issue::SymbolDescriptions);
        }
        if common.is_helper_symbol {
            writer.warnings.map(Issue::HelperSymbols);
        }
        let item = match entry.value() {
            Symbol::Point(point) => writer.point_symbol(number, common, point)?,
            Symbol::Line(line) => writer.line_symbol(number, common, LineParts::single(line))?,
            Symbol::Area(area) => writer.area_symbol(number, common, area, None)?,
            Symbol::Rectangle(rectangle) => writer.rectangle_symbol(number, common, rectangle)?,
            Symbol::Text(text) => {
                let variants = variants.get(&id).map_or(&[][..], Vec::as_slice);
                let written = writer.text_symbol(number, common, text, variants)?;
                writer.written.text_variants.insert(id, written);
                continue;
            }
            Symbol::CombinedArea(combined) => {
                let parts = with_shared_lines(parts_of_area(combined), symbols);
                let Some((area, border)) = area_with_border(&parts, symbols) else {
                    writer.breakdown(id, number, common, &parts)?;
                    continue;
                };
                let border = writer.border(number, common, border)?;
                writer.area_symbol(number, common, area, border)?
            }
            Symbol::CombinedLine(combined) => {
                let parts = with_shared_lines(parts_of_line(combined), symbols);
                let Some(lines) = one_line(&parts, symbols) else {
                    writer.breakdown(id, number, common, &parts)?;
                    continue;
                };
                writer.line_symbol(number, common, lines)?
            }
        };
        let parts = vec![WrittenPart::Item(item)];
        writer.written.parts.insert(id, parts);
    }
    Ok(writer.written)
}

fn parts_of_area(combined: &CombinedAreaSymbol) -> Vec<Part<'_>> {
    let parts = combined.components.iter().filter_map(|part| match part {
        Component::Public(id) => id.map(|id| Part::Public(id.into())),
        Component::Private(AreaOrLineSymbol::Area(area)) => Some(Part::Area(area)),
        Component::Private(AreaOrLineSymbol::Line(line)) => Some(Part::Line(line)),
    });
    parts.collect()
}

fn parts_of_line(combined: &CombinedLineSymbol) -> Vec<Part<'_>> {
    let parts = combined.components.iter().filter_map(|part| match part {
        Component::Public(id) => id.map(|id| Part::Public(id.into())),
        Component::Private(line) => Some(Part::Line(line)),
    });
    parts.collect()
}

/// The lines of one line symbol, if it can draw all parts.
fn one_line<'a>(parts: &[Part<'a>], symbols: &'a SymbolSet) -> Option<LineParts<'a>> {
    let lines = parts.iter().map(|part| match part {
        Part::Line(line) => Some(*line),
        Part::Public(id) => match symbols.get(*id)? {
            Symbol::Line(line) => Some(&**line),
            _ => None,
        },
        Part::Area(_) => None,
    });
    LineParts::assign(&lines.collect::<Option<Vec<_>>>()?)
}

/// The border of an area.
enum Border<'a> {
    /// A symbol of its own.
    Symbol(SymbolId),
    /// Lines that only the area has.
    Lines(LineParts<'a>),
}

/// The border that `parts` make, if one line symbol can draw them.
fn border<'a>(parts: &[Part<'a>], symbols: &'a SymbolSet) -> Option<Border<'a>> {
    let [Part::Public(id)] = parts else {
        return one_line(parts, symbols).map(Border::Lines);
    };
    let is_line = match symbols.get(*id)? {
        Symbol::Line(_) => true,
        // Only if it is written as one line symbol, under its own number.
        Symbol::CombinedLine(combined) => one_line(&parts_of_line(combined), symbols).is_some(),
        _ => false,
    };
    is_line.then_some(Border::Symbol(*id))
}

/// `parts` with another combined line symbol in the place of those that are the same as
/// all of its parts. Reading copies them from it, as only OCAD and Mapper can have a
/// combined symbol in another.
fn with_shared_lines<'a>(mut parts: Vec<Part<'a>>, symbols: &'a SymbolSet) -> Vec<Part<'a>> {
    for symbol in symbols {
        let Symbol::CombinedLine(combined) = symbol.value() else {
            continue;
        };
        let shared = parts_of_line(combined);
        // Not all of the parts: two symbols that are the same would name each other.
        if shared.len() < 2 || shared.len() >= parts.len() {
            continue;
        }
        let place = parts.windows(shared.len()).position(|some| some == shared);
        if let Some(start) = place {
            let shared = start..start + shared.len();
            let _same = parts.splice(shared, [Part::Public(symbol.id())]);
        }
    }
    parts
}

/// The area and the lines of one area symbol with a border, or without, if the
/// parts are that.
fn area_with_border<'a>(
    parts: &[Part<'a>],
    symbols: &'a SymbolSet,
) -> Option<(&'a AreaSymbol, Option<Border<'a>>)> {
    let area_of = |part: &Part<'a>| match part {
        Part::Area(area) => Some(*area),
        Part::Public(id) => match symbols.get(*id)? {
            Symbol::Area(area) => Some(&**area),
            _ => None,
        },
        Part::Line(_) => None,
    };
    // The area is first or last. The others are lines, or make no border.
    let (area, lines) = match parts {
        [first, lines @ ..] if area_of(first).is_some() => (area_of(first)?, lines),
        [lines @ .., last] => (area_of(last)?, lines),
        [] => return None,
    };
    if lines.is_empty() {
        return Some((area, None));
    }
    Some((area, Some(border(lines, symbols)?)))
}

impl<'a> LineParts<'a> {
    /// A single line symbol: the main line, or the double line if it has
    /// borders. Borders that draw nothing do not matter on a dashed line, whose
    /// dashes fit the main line better.
    fn single(line: &'a LineSymbol) -> Self {
        if line.border.is_some() && (!line.is_dashed || has_visible_border(line)) {
            Self {
                double: Some(line),
                ..Self::default()
            }
        } else {
            Self {
                main: Some(line),
                ..Self::default()
            }
        }
    }

    /// Up to three lines as main line, framing and double line, chosen as
    /// Mapper chooses them, if they fit those roles.
    fn assign(lines: &[&'a LineSymbol]) -> Option<Self> {
        let (mut main, mut framing, mut double) = match *lines {
            [single] => return Some(Self::single(single)),
            [first, second] => (Some(first), Some(second), None),
            [first, second, third] => (Some(first), Some(second), Some(third)),
            _ => return None,
        };
        if !may_be_double(double) {
            if may_be_double(main) {
                std::mem::swap(&mut main, &mut double);
            } else if may_be_double(framing) {
                std::mem::swap(&mut framing, &mut double);
            } else if double.is_some() {
                return None;
            }
        }
        if !may_be_framing(framing) {
            if main.is_none() || may_be_framing(main) {
                std::mem::swap(&mut main, &mut framing);
            } else if framing.is_some() {
                return None;
            }
        }
        if !main.is_some_and(|main| main.border.is_none()) {
            if main.is_some() {
                return None;
            }
            std::mem::swap(&mut main, &mut framing);
        }
        Some(Self {
            main,
            framing,
            double,
        })
    }
}

pub(super) fn has_point_symbols(line: &LineSymbol) -> bool {
    let mid = line.mid_symbol.as_deref();
    [
        mid.map(|mid| &mid.symbol),
        mid.and_then(|mid| mid.second.as_ref()),
        line.start_symbol.as_deref(),
        line.end_symbol.as_deref(),
        line.dash_symbol.as_ref().map(|dash| &dash.symbol),
    ]
    .into_iter()
    .flatten()
    .any(|point| !super::point::is_empty(point))
}

fn has_visible_border(line: &LineSymbol) -> bool {
    let is_visible =
        |border: &LineSymbolBorder| border.width.get() > 0. && border.color != SymbolColor::NoColor;
    match line.border.as_deref() {
        Some(BorderStyle::SymmetricBorder { both }) => is_visible(both),
        Some(BorderStyle::AsymmetricBorder { left, right }) => {
            is_visible(left) || is_visible(right)
        }
        None => false,
    }
}

fn may_be_double(line: Option<&LineSymbol>) -> bool {
    line.is_some_and(|line| {
        line.border.is_some()
            && !matches!(line.cap_style, CapStyle::Pointed)
            && !has_point_symbols(line)
    })
}

fn may_be_framing(line: Option<&LineSymbol>) -> bool {
    line.is_some_and(|line| {
        line.border.is_none()
            && !line.is_dashed
            && !matches!(line.cap_style, CapStyle::Pointed)
            && !has_point_symbols(line)
    })
}

pub(super) struct Writer<'a> {
    pub(super) colors: &'a ColorWriter,
    /// The red, green and blue of each color number, for icons.
    rgb: Vec<[f64; 3]>,
    pub(super) warnings: &'a mut Warnings,
    written: WrittenSymbols,
    pub(super) numbers: Numbers,
    pub(super) own_number: HashMap<SymbolId, i32>,
}

/// The bytes of one OCAD symbol, built up from its base, its structure and
/// its elements.
pub(super) struct SymbolBytes {
    pub(super) base: BaseSymbol,
    /// The code of the symbol in the map, for warnings.
    pub(super) code: Code,
    rest: Vec<u8>,
    colors: Vec<u16>,
    custom_icon: Option<Icon>,
    /// Whether a number did not fit the file.
    is_out_of_range: bool,
    /// Whether a length was rounded to 0.
    is_too_short: bool,
}

impl SymbolBytes {
    /// `value` as a whole number from `least` to `most`. If it is outside, that is
    /// reported when the symbol is finished.
    fn fit(&mut self, value: f64, least: impl Into<f64>, most: impl Into<f64>) -> f64 {
        let value = value.round();
        let nearest = value.max(least.into()).min(most.into());
        self.is_out_of_range |= value != nearest;
        nearest
    }

    pub(super) fn fit_i16(&mut self, value: f64) -> i16 {
        self.fit(value, i16::MIN, i16::MAX) as i16
    }

    pub(super) fn fit_u16(&mut self, value: f64) -> u16 {
        self.fit(value, u16::MIN, u16::MAX) as u16
    }

    /// `mm` in file units. If that is 0 for a length that is not, it is reported
    /// when the symbol is finished.
    fn units(&mut self, mm: f64) -> f64 {
        // Mapper counts in thousandths of a millimetre: less is a rounding error.
        const SHORTEST: f64 = 0.0005;
        let units = to_units(mm);
        self.is_too_short |= units == 0. && mm.abs() >= SHORTEST;
        units
    }

    /// A length in millimetres as a file length.
    pub(super) fn units_i16(&mut self, mm: f64) -> i16 {
        let units = self.units(mm);
        self.fit_i16(units)
    }

    /// A length in millimetres as a file length.
    pub(super) fn units_u16(&mut self, mm: f64) -> u16 {
        let units = self.units(mm);
        self.fit_u16(units)
    }

    pub(super) fn append(&mut self, value: &impl for<'b> BinWrite<Args<'b> = ()>) -> Result<()> {
        let mut cursor = Cursor::new(&mut self.rest);
        cursor.set_position(cursor.get_ref().len() as u64);
        value.write_le(&mut cursor)?;
        Ok(())
    }
}

impl Writer<'_> {
    /// Start a symbol with what `common` says of it.
    pub(super) fn start(
        &mut self,
        number: i32,
        symbol_type: SymbolType,
        common: &SymbolCommon,
    ) -> SymbolBytes {
        let mut base = BaseSymbol::new(number, symbol_type);
        for (unit, slot) in common
            .name
            .encode_utf16()
            .zip(base.description.iter_mut().take(NAME_UNITS))
        {
            *slot = unit;
        }
        if common.is_protected {
            base.status |= BaseSymbol::PROTECTED;
        }
        if common.is_hidden {
            base.status |= BaseSymbol::HIDDEN;
        }
        let custom_icon = common.custom_icon.as_deref().and_then(|url| {
            let icon = super::icon::custom(url);
            if icon.is_none() {
                self.warnings.symbol(common.code, Issue::UnreadableIcon);
            }
            icon
        });
        SymbolBytes {
            base,
            code: common.code,
            rest: Vec::new(),
            colors: Vec::new(),
            custom_icon,
            is_out_of_range: false,
            is_too_short: false,
        }
    }

    /// Add a symbol that draws `extent` file units beyond its objects'
    /// coordinates to those written, and return its place among them.
    /// `picture` is its icon, unless it has a custom one.
    pub(super) fn finish(
        &mut self,
        bytes: SymbolBytes,
        extent: i32,
        picture: Picture,
    ) -> Result<usize> {
        let SymbolBytes {
            mut base,
            code,
            rest,
            mut colors,
            custom_icon,
            is_out_of_range,
            is_too_short,
        } = bytes;
        if is_out_of_range {
            self.warnings.symbol(code, Issue::OutOfRange);
        }
        if is_too_short {
            self.warnings.symbol(code, Issue::LengthTooShort);
        }
        colors.sort_unstable();
        colors.dedup();
        base.color_count = if colors.len() > base.colors.len() {
            -1
        } else {
            // At most 14.
            colors.len() as i16
        };
        for (slot, color) in base.colors.iter_mut().zip(&colors) {
            *slot = *color;
        }
        base.icon = custom_icon.unwrap_or_else(|| picture.icon(&self.rgb));
        base.extent = extent;
        base.size = i32::try_from(BaseSymbol::SIZE + rest.len())
            .map_err(|_too_large| Error::TooMany("symbol data"))?;
        let mut bytes = Cursor::new(Vec::new());
        base.write_le(&mut bytes)?;
        let mut bytes = bytes.into_inner();
        bytes.extend(rest);
        self.written
            .items
            .push((SymbolIndexEntry::default(), bytes));
        self.written.bases.push(base);
        Ok(self.written.bases.len() - 1)
    }

    /// The color number for `color`, noted as used by `bytes`.
    pub(super) fn color(&self, bytes: &mut SymbolBytes, color: SymbolColor) -> Option<u16> {
        let number = self.colors.number(color)?;
        bytes.colors.push(number);
        Some(number)
    }

    /// The number of the symbol for the border of an area. A line that only the
    /// area has is written as a symbol of its own.
    fn border(
        &mut self,
        number: i32,
        common: &SymbolCommon,
        border: Option<Border<'_>>,
    ) -> Result<Option<i32>> {
        Ok(match border {
            Some(Border::Symbol(id)) => self.own_number.get(&id).copied(),
            Some(Border::Lines(lines)) => {
                let name = format!("Border of {}", common.name);
                let (number, common) = self.private_part(number, common, name);
                self.line_symbol(number, &common, lines)?;
                Some(number)
            }
            None => None,
        })
    }

    /// One OCAD symbol per part of the combined symbol `id` that is its own. The
    /// first gets the symbol's own number and icon.
    fn breakdown(
        &mut self,
        id: SymbolId,
        number: i32,
        common: &SymbolCommon,
        parts: &[Part<'_>],
    ) -> Result<()> {
        self.warnings
            .symbol(common.code, Issue::CombinedSymbolBrokenDown);
        let mut is_first = true;
        let mut written = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            if let Part::Public(id) = part {
                written.push(WrittenPart::Symbol(*id));
                continue;
            }
            let name = format!("{} - part {}", common.name, index + 1);
            let (number, common) = if std::mem::take(&mut is_first) {
                let common = common.clone();
                (number, SymbolCommon { name, ..common })
            } else {
                self.private_part(number, common, name)
            };
            written.push(WrittenPart::Item(match part {
                Part::Line(line) => self.line_symbol(number, &common, LineParts::single(line))?,
                Part::Area(area) => self.area_symbol(number, &common, area, None)?,
                Part::Public(_) => continue,
            }));
        }
        self.written.parts.insert(id, written);
        Ok(())
    }

    /// The number and properties of a symbol called `name` for a part of the
    /// symbol numbered `number`.
    fn private_part(
        &mut self,
        number: i32,
        common: &SymbolCommon,
        name: String,
    ) -> (i32, SymbolCommon) {
        let common = SymbolCommon {
            name,
            custom_icon: None,
            ..common.clone()
        };
        (self.numbers.claim(number), common)
    }
}
