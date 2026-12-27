//! The `<symbols>` section: the symbol set and each kind of symbol.

mod area;
mod combined;
mod line;
mod point;
mod text;

use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

use crate::colors::ColorSet;
use crate::symbols::{
    AreaOrLineSymbol, AreaSymbol, CombinedAreaSymbol, CombinedSymbol, Component, LineSymbol,
    PointSymbol, RectangleSymbol, Symbol, SymbolCommon, SymbolId, SymbolKind, SymbolSet,
    TextSymbol,
};
use crate::xml::attrs::{parse_attr, parse_attr_raw, try_get_attr, try_get_attr_raw};
use crate::xml::colors::FileColors;
use crate::xml::{Error, Result, Section};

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
        let mut common = Self::default();
        for attr in element.attributes().filter_map(Result::ok) {
            match attr.key.local_name().as_ref() {
                "name" => common.name = parse_attr(attr).unwrap_or_default(),
                "code" => common.code = parse_attr_raw(attr.value).unwrap_or_default(),
                "is_helper_symbol" => common.is_helper_symbol = attr.as_bool().unwrap_or(false),
                "is_hidden" => common.is_hidden = attr.as_bool().unwrap_or(false),
                "is_protected" => common.is_protected = attr.as_bool().unwrap_or(false),
                _ => {}
            }
        }
        common
    }

    /// Write the `<symbol>` opening tag and the `<description>` that follows it.
    /// Only a symbol in the set has an `index`.
    pub(in crate::xml) fn write_open<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_type: &str,
        index: Option<usize>,
    ) -> Result<()> {
        let mut bs = BytesStart::new("symbol").with_attributes([("type", symbol_type)]);
        if let Some(index) = index {
            bs.push_attribute(("id", index.to_string().as_str()));
        }
        bs.push_attribute(("code", self.code.to_string().as_str()));
        if !self.name.is_empty() {
            bs.push_attribute(("name", self.name.as_str()));
        }
        if self.is_hidden {
            bs.push_attribute(("is_hidden", "true"));
        }
        if self.is_helper_symbol {
            bs.push_attribute(("is_helper_symbol", "true"));
        }
        if self.is_protected {
            bs.push_attribute(("is_protected", "true"));
        }
        writer.write_event(Event::Start(bs))?;

        if !self.description.is_empty() {
            writer.write_event(Event::Start(BytesStart::new("description")))?;
            writer.write_event(Event::Text(BytesText::new(&self.description)))?;
            writer.write_event(Event::End(BytesEnd::new("description")))?;
        }
        Ok(())
    }

    /// Write the `<icon>` and close the `<symbol>`.
    pub(in crate::xml) fn write_close<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
    ) -> Result<()> {
        if let Some(icon) = &self.custom_icon {
            writer.write_event(Event::Empty(
                BytesStart::new("icon").with_attributes([("src", icon.as_str())]),
            ))?;
        }
        writer.write_event(Event::End(BytesEnd::new("symbol")))?;
        Ok(())
    }
}

impl Symbol {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        element: &BytesStart<'_>,
        color_set: &FileColors,
    ) -> Result<(usize, Self, Vec<UnresolvedComponent>)> {
        let id = try_get_attr_raw(element, "id")
            .ok()
            .flatten()
            .ok_or(Error::MissingSymbolId)?;
        let symbol_type = try_get_attr_raw(element, "type")
            .ok()
            .flatten()
            .unwrap_or(u8::MAX);
        let common = SymbolCommon::parse(element);

        // Components can only be resolved once every symbol is parsed.
        let mut unresolved = Vec::new();
        let symbol = match symbol_type {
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
            _ => {
                return Err(Error::UnknownSymbolType(symbol_type));
            }
        };

        Ok((id, symbol, unresolved))
    }

    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_set: &SymbolSet,
        color_set: &ColorSet,
        index: usize,
    ) -> Result<()> {
        let common = self.common();
        common.write_open(writer, self.kind().type_id(), Some(index))?;
        match self {
            Self::Line(symbol) => symbol.write_body(writer, color_set),
            Self::Area(symbol) => symbol.write_body(writer, color_set),
            Self::Point(symbol) => symbol.write_body(writer, color_set),
            Self::Text(symbol) => symbol.write_body(writer, color_set),
            Self::Rectangle(symbol) => outline(symbol).write_body(writer, color_set),
            Self::CombinedArea(symbol) => symbol.write_body(writer, symbol_set, color_set),
            Self::CombinedLine(symbol) => symbol.write_body(writer, symbol_set, color_set),
        }?;
        common.write_close(writer)
    }
}

impl SymbolSet {
    /// The integer the format stores for a symbol reference. No symbol,
    /// or a removed one, is the format's `-1` sentinel.
    pub(in crate::xml) fn file_index(&self, id: Option<impl Into<SymbolId>>) -> i32 {
        id.and_then(|id| self.index_of(id.into()))
            .map_or(-1, |index| index as i32)
    }

    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        element: &BytesStart<'_>,
        colors: &FileColors,
    ) -> Result<Self> {
        let symbol_set_name = try_get_attr(element, "id")?.unwrap_or_else(|| "Custom".to_owned());
        let count = try_get_attr_raw(element, "count")
            .ok()
            .flatten()
            .unwrap_or(1);

        let mut symbols = vec![None; count];
        let mut components = vec![Vec::new(); count];

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(bytes_start) => {
                    if matches!(bytes_start.local_name().as_ref(), "symbol") {
                        let (symbol_id, symbol, combined_components) =
                            Symbol::parse(reader, &bytes_start, colors)?;
                        if symbol_id >= symbols.len() {
                            return Err(Error::SymbolIdOutOfRange(symbol_id));
                        }
                        if symbols[symbol_id].is_some() {
                            return Err(Error::DuplicateSymbolId(symbol_id));
                        }
                        components[symbol_id] = combined_components;
                        symbols[symbol_id] = Some(symbol);
                    }
                }
                Event::End(bytes_end) => {
                    if matches!(bytes_end.local_name().as_ref(), "symbols") {
                        break;
                    }
                }
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::Symbols));
                }
                _ => (),
            }
        }
        let symbols: Vec<Symbol> = symbols
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or(Error::SymbolCountMismatch)?;

        let lines = combined_lines(&symbols, &components);
        let symbols = symbols
            .into_iter()
            .zip(lines)
            .map(|(symbol, is_line)| match symbol {
                Symbol::CombinedArea(combined) if is_line => combined.into_line().into(),
                symbol => symbol,
            })
            .collect();
        let mut symbol_set = Self {
            symbols,
            name: symbol_set_name,
        };
        symbol_set.resolve_components(components)?;
        if symbol_set.has_cycle() {
            return Err(crate::Error::CyclicSymbolDefinition.into());
        }

        Ok(symbol_set)
    }

    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        colors: &ColorSet,
    ) -> Result<()> {
        writer.write_event(Event::Start(BytesStart::new("symbols").with_attributes([
            ("count", self.len().to_string().as_str()),
            ("id", self.name.as_str()),
        ])))?;
        writer.get_mut().write_all(b"\n".as_slice())?;
        for (index, symbol) in self.values().enumerate() {
            symbol.write(writer, self, colors, index)?;
            writer.get_mut().write_all(b"\n".as_slice())?;
        }
        writer.write_event(Event::End(BytesEnd::new("symbols")))?;
        Ok(())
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
                    .find_at(file_index)
                    .ok_or(Error::SymbolSetIndexOutOfRange(file_index))?;
                let kind = component.kind();
                let path = component.as_path();
                let line = component.as_line_path();
                match self.symbols.get_at_mut(index) {
                    Some(Symbol::CombinedArea(combined)) => set_public(
                        combined,
                        position,
                        path.ok_or(Error::CombinedSymbolContainsPointOrText(kind))?,
                    ),
                    Some(Symbol::CombinedLine(combined)) => set_public(
                        combined,
                        position,
                        line.ok_or(Error::CombinedLineSymbolContainsNonLine(kind))?,
                    ),
                    // No other symbol has components.
                    _ => (),
                }
            }
        }
        Ok(())
    }

    /// Whether some combined symbol contains itself.
    fn has_cycle(&self) -> bool {
        self.iter().any(|symbol| {
            self.symbols_reached_by(symbol.symbol())
                .any(|(id, _)| id == symbol.id())
        })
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

/// Which of the combined symbols read from a file are combined line symbols.
///
/// The format has one combined symbol type, so every combined symbol is read
/// as an area symbol. One is a line symbol if it reaches a line and no area. If
/// it reaches neither there is nothing to tell by: it stays an area, unless a
/// line symbol names it, which can only name lines. `components` holds each
/// symbol's public components that name a symbol, by file index.
fn combined_lines(symbols: &[Symbol], components: &[Vec<UnresolvedComponent>]) -> Vec<bool> {
    // Whether each symbol itself, or a combined symbol through its components
    // at any depth, is as `is` says.
    let reaches = |is: &dyn Fn(&Symbol) -> bool| {
        let mut found: Vec<bool> = symbols.iter().map(is).collect();
        while let Some(index) = (0..found.len()).find(|&index| {
            !found[index]
                && components[index]
                    .iter()
                    .any(|component| found.get(component.file_index) == Some(&true))
        }) {
            found[index] = true;
        }
        found
    };
    let reaches_line = reaches(&|symbol| match symbol {
        Symbol::Line(_) => true,
        Symbol::CombinedArea(combined) => combined
            .private_components()
            .any(|component| matches!(component, AreaOrLineSymbol::Line(_))),
        _ => false,
    });
    let reaches_other = reaches(&|symbol| match symbol {
        Symbol::Line(_) => false,
        Symbol::CombinedArea(combined) => combined.has_private_area(),
        _ => true,
    });

    let mut lines: Vec<bool> = symbols
        .iter()
        .enumerate()
        .map(|(index, symbol)| {
            matches!(symbol, Symbol::CombinedArea(_))
                && reaches_line[index]
                && !reaches_other[index]
        })
        .collect();
    let mut pending: Vec<usize> = (0..lines.len()).filter(|&index| lines[index]).collect();
    while let Some(index) = pending.pop() {
        for component in &components[index] {
            let named = component.file_index;
            if matches!(symbols.get(named), Some(Symbol::CombinedArea(_))) && !lines[named] {
                lines[named] = true;
                pending.push(named);
            }
        }
    }
    lines
}
