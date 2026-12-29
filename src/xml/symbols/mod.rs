//! The `<symbols>` section: the symbol set and each kind of symbol.

mod area;
mod combined;
mod line;
mod point;
mod text;

use std::collections::BTreeMap;

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::colors::ColorSet;
use crate::symbols::components_first;
use crate::symbols::{
    AreaOrLineSymbol, AreaSymbol, CombinedAreaSymbol, CombinedSymbol, Component, LinePathSymbolId,
    LineSymbol, PathSymbolId, PointSymbol, RectangleSymbol, Symbol, SymbolCommon, SymbolKind,
    SymbolSet, TextSymbol,
};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr, attr_or, bad_attribute, required};
use crate::xml::tag::{Tag, new_line};
use crate::xml::{Error, Result};
use crate::{Code, Handle};

/// A public component read from the file, to resolve once every symbol is
/// parsed.
#[derive(Debug, Clone, Copy)]
pub(in crate::xml) struct UnresolvedComponent {
    /// The component's place among the combined symbol's components.
    pub(in crate::xml) position: usize,
    /// The file index of the symbol it names.
    pub(in crate::xml) file_index: usize,
}

impl SymbolCommon {
    /// The properties a `<symbol>` opening tag has. The rest are elements in it.
    pub(in crate::xml) fn parse(element: &BytesStart<'_>) -> Self {
        Self {
            name: attr_or(element, "name", String::new()),
            code: attr_or(element, "code", Code::default()),
            is_helper_symbol: attr_or(element, "is_helper_symbol", false),
            is_hidden: attr_or(element, "is_hidden", false),
            is_protected: attr_or(element, "is_protected", false),
            ..Self::default()
        }
    }

    /// Writes the `<symbol>` with the `body` of its kind. Only a symbol in the
    /// set has an `index`.
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        kind: SymbolKind,
        index: Option<usize>,
        body: impl FnOnce(&mut Writer<W>) -> Result<()>,
    ) -> Result<()> {
        Tag::new("symbol")
            .attr("type", kind.type_id())
            .optional("id", index)
            .attr("code", self.code)
            .optional("name", (!self.name.is_empty()).then_some(&self.name))
            .flag("is_hidden", self.is_hidden)
            .flag("is_helper_symbol", self.is_helper_symbol)
            .flag("is_protected", self.is_protected)
            .content(writer, |writer| {
                if !self.description.is_empty() {
                    Tag::new("description").text(writer, &self.description)?;
                }
                body(writer)?;
                if let Some(icon) = &self.custom_icon {
                    Tag::new("icon").attr("src", icon).empty(writer)?;
                }
                Ok(())
            })
    }
}

impl Symbol {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
        color_set: &FileColors,
    ) -> Result<(Self, Vec<UnresolvedComponent>)> {
        let common = SymbolCommon::parse(element);

        // Components can only be resolved once every symbol is parsed.
        let mut unresolved = Vec::new();
        let symbol = match required::<u8>(element, "type")? {
            1 => Self::Point(Box::new(PointSymbol::parse(reader, color_set, common)?)),
            2 => Self::Line(Box::new(LineSymbol::parse(reader, color_set, common)?)),
            4 => Self::Area(Box::new(AreaSymbol::parse(reader, color_set, common)?)),
            8 => Self::Text(Box::new(TextSymbol::parse(reader, color_set, common)?)),
            16 => {
                // Reclassified as a line symbol later if its components say so.
                let (symbol, components) = CombinedAreaSymbol::parse(reader, color_set, common)?;
                unresolved = components;

                Self::CombinedArea(Box::new(symbol))
            }
            unknown => return Err(bad_attribute(element, "type", unknown)),
        };

        Ok((symbol, unresolved))
    }

    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_set: &SymbolSet,
        color_set: &ColorSet,
        index: usize,
    ) -> Result<()> {
        let body = |writer: &mut Writer<W>| match self {
            Self::Line(symbol) => symbol.write_body(writer, color_set),
            Self::Area(symbol) => symbol.write_body(writer, color_set),
            Self::Point(symbol) => symbol.write_body(writer, color_set),
            Self::Text(symbol) => symbol.write_body(writer, color_set),
            Self::Rectangle(symbol) => outline(symbol).write_body(writer, color_set),
            Self::CombinedArea(symbol) => {
                symbol.write_body(writer, symbol_set, |part, writer| match part {
                    AreaOrLineSymbol::Area(part) => part.write(writer, color_set),
                    AreaOrLineSymbol::Line(part) => part.write(writer, color_set),
                })
            }
            Self::CombinedLine(symbol) => symbol.write_body(writer, symbol_set, |part, writer| {
                part.write(writer, color_set)
            }),
        };
        self.common().write(writer, self.kind(), Some(index), body)
    }
}

impl SymbolSet {
    /// The integer the format stores for a symbol reference. No symbol, a
    /// removed one or one of a kind `id` cannot name is the format's `-1`.
    pub(in crate::xml) fn file_index(&self, id: Option<impl Handle<Item = Symbol>>) -> i32 {
        id.and_then(|id| self.position(id))
            .map_or(-1, |index| index as i32)
    }

    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
        colors: &FileColors,
    ) -> Result<Self> {
        let name = attr(element, "id")?.unwrap_or_else(|| "Custom".to_owned());

        // By id. The file can have the symbols in any order.
        let mut read = BTreeMap::new();
        reader.children("symbols", |reader, name, element| {
            if name == "symbol" {
                let id = required::<usize>(element, "id")?;
                let symbol = Symbol::parse(reader, element, colors)?;
                if read.insert(id, symbol).is_some() {
                    return Err(Error::Malformed(format!("two symbols have the id {id}")));
                }
            }
            Ok(())
        })?;
        if let Some((position, _)) = read.keys().enumerate().find(|(i, id)| i != *id) {
            return Err(Error::UnknownSymbol(position));
        }
        let (symbols, components): (Vec<_>, Vec<_>) = read.into_values().unzip();

        let named: Vec<Vec<usize>> = components
            .iter()
            .map(|components| components.iter().map(|c| c.file_index).collect())
            .collect();
        let highest = named.iter().flatten().max();
        if let Some(&unknown) = highest.filter(|&&index| index >= symbols.len()) {
            return Err(Error::UnknownSymbol(unknown));
        }

        let all: Vec<&Symbol> = symbols.iter().collect();
        let lines = combined_lines(&all, &named).ok_or(crate::Error::Cycle)?;
        let mut symbol_set = Self::new(name);
        for (symbol, is_line) in symbols.into_iter().zip(lines) {
            let _id = symbol_set.add(match symbol {
                Symbol::CombinedArea(combined) if is_line => combined.into_line().into(),
                symbol => symbol,
            });
        }
        symbol_set.resolve_components(components)?;
        Ok(symbol_set)
    }

    /// Which symbols are combined line symbols once they are written and read back,
    /// or `None` if one contains itself.
    pub(in crate::xml) fn combined_lines_when_read(&self) -> Option<Vec<bool>> {
        let symbols: Vec<_> = self.values().collect();
        combined_lines(&symbols, &self.component_positions())
    }

    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        colors: &ColorSet,
    ) -> Result<()> {
        Tag::new("symbols")
            .attr("count", self.len())
            .attr("id", &self.name)
            .content(writer, |writer| {
                new_line(writer)?;
                for (index, symbol) in self.values().enumerate() {
                    symbol.write(writer, self, colors, index)?;
                    new_line(writer)?;
                }
                Ok(())
            })
    }

    /// Points each public component read from the file at the symbol it names.
    ///
    /// # Errors
    ///
    /// Returns an error if a component names no symbol or one its combined
    /// symbol may not contain.
    fn resolve_components(&mut self, components: Vec<Vec<UnresolvedComponent>>) -> Result<()> {
        for (index, components) in components.into_iter().enumerate() {
            for UnresolvedComponent {
                position,
                file_index,
            } in components
            {
                let component = self
                    .at(file_index)
                    .ok_or(Error::UnknownSymbol(file_index))?;
                let kind = component.kind();
                let path = component.narrow::<PathSymbolId>();
                let line = component.narrow::<LinePathSymbolId>();
                match self.at_mut(index) {
                    Some(Symbol::CombinedArea(combined)) => {
                        set_public(combined, position, path.ok_or(Error::ComponentKind(kind))?);
                    }
                    Some(Symbol::CombinedLine(combined)) => {
                        set_public(combined, position, line.ok_or(Error::ComponentKind(kind))?);
                    }
                    // No other symbol has components.
                    _ => (),
                }
            }
        }
        Ok(())
    }
}

impl SymbolKind {
    /// The `type` attribute the `.omap` format stores for this kind. The format
    /// has no combined line symbol, so both combined kinds write `16`.
    pub(in crate::xml) fn type_id(self) -> &'static str {
        match self {
            Self::Point => "1",
            // Mapper has no rectangles.
            Self::Line | Self::Rectangle => "2",
            Self::Area => "4",
            Self::Text => "8",
            Self::CombinedArea | Self::CombinedLine => "16",
        }
    }
}

/// The line symbol that draws the outline of `rectangle`.
fn outline(rectangle: &RectangleSymbol) -> LineSymbol {
    let mut line = LineSymbol::new(rectangle.common.code, &rectangle.common.name);
    line.color = rectangle.color;
    line.line_width = rectangle.line_width;
    line.join_style = rectangle.join_style;
    line
}

/// Points the public component at `position` at `id`. Does nothing if there is
/// no public component there.
fn set_public<Id, S>(combined: &mut CombinedSymbol<Id, S>, position: usize, id: Id) {
    if let Some(Component::Public(slot)) = combined.components.get_mut(position) {
        *slot = Some(id);
    }
}

/// What a symbol is, or reaches through its components at any depth.
#[derive(Clone, Copy, Default)]
struct Reaches {
    line: bool,
    /// Anything but a line.
    other: bool,
}

/// Which of the combined symbols in a file are combined line symbols, or `None` if
/// one contains itself.
///
/// The format has one combined symbol type, so what `symbols` has them as does not
/// count. One is a line symbol if it reaches a line and no area. If it reaches
/// neither there is nothing to tell by: it is an area, unless a line symbol names
/// it, which can only name lines. `components` has the indices of each symbol's
/// public components.
fn combined_lines(symbols: &[&Symbol], components: &[Vec<usize>]) -> Option<Vec<bool>> {
    let order = components_first(components)?;
    let mut reaches = vec![Reaches::default(); symbols.len()];
    for &index in &order {
        let mut reached = match symbols[index] {
            Symbol::Line(_) => Reaches {
                line: true,
                other: false,
            },
            Symbol::CombinedArea(combined) => Reaches {
                line: combined
                    .private_components()
                    .any(|component| matches!(component, AreaOrLineSymbol::Line(_))),
                other: combined.has_private_area(),
            },
            Symbol::CombinedLine(combined) => Reaches {
                line: combined.private_components().next().is_some(),
                other: false,
            },
            _ => Reaches {
                line: false,
                other: true,
            },
        };
        for &component in &components[index] {
            let part = reaches[component];
            reached.line |= part.line;
            reached.other |= part.other;
        }
        reaches[index] = reached;
    }
    let is_combined = |index: usize| {
        matches!(
            symbols[index],
            Symbol::CombinedArea(_) | Symbol::CombinedLine(_)
        )
    };
    let mut lines: Vec<bool> = (0..symbols.len())
        .map(|index| is_combined(index) && reaches[index].line && !reaches[index].other)
        .collect();
    for &index in order.iter().rev().filter(|&&index| is_combined(index)) {
        if lines[index] {
            for &component in &components[index] {
                lines[component] |= is_combined(component);
            }
        }
    }
    Some(lines)
}
