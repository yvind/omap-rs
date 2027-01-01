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
use crate::symbols::{
    AreaOrLineSymbol, AreaSymbol, CombinedAreaSymbol, CombinedSymbol, Component, LineSymbol,
    PointSymbol, RectangleSymbol, Symbol, SymbolCommon, SymbolKind, SymbolSet, TextSymbol,
};
use crate::warning::{Issue, Warnings};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr, attr_or, bad_attribute, required};
use crate::xml::tag::{Tag, new_line};
use crate::xml::{Error, Result};
use crate::{Code, Handle};
use combined::{FilePart, FileParts};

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
    ) -> Result<(Self, Vec<FilePart>)> {
        let common = SymbolCommon::parse(element);

        // Parts can only be resolved once every symbol is parsed.
        let mut parts = Vec::new();
        let symbol = match required::<u8>(element, "type")? {
            1 => Self::Point(Box::new(PointSymbol::parse(reader, color_set, common)?)),
            2 => Self::Line(Box::new(LineSymbol::parse(reader, color_set, common)?)),
            4 => Self::Area(Box::new(AreaSymbol::parse(reader, color_set, common)?)),
            8 => Self::Text(Box::new(TextSymbol::parse(reader, color_set, common)?)),
            16 => {
                // It can be a combined line symbol, which its parts tell.
                let (symbol, read) = CombinedAreaSymbol::parse(reader, color_set, common)?;
                parts = read;
                Self::CombinedArea(Box::new(symbol))
            }
            unknown => return Err(bad_attribute(element, "type", unknown)),
        };

        Ok((symbol, parts))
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
        warnings: &mut Warnings,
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
        let (mut symbols, parts): (Vec<_>, Vec<_>) = read.into_values().unzip();
        let named = parts.iter().flatten().filter_map(|part| match part {
            Component::Public(index) => *index,
            Component::Private(_) => None,
        });
        if let Some(unknown) = named.max().filter(|&index| index >= symbols.len()) {
            return Err(Error::UnknownSymbol(unknown));
        }

        let mut file_parts = FileParts::new(&symbols, &parts);
        let mut flat = Vec::new();
        for (index, symbol) in symbols.iter().enumerate() {
            if matches!(symbol, Symbol::CombinedArea(_)) {
                if file_parts.is_nested(index) {
                    warnings.symbol(symbol.code(), Issue::CombinedInCombined);
                }
                flat.push((index, file_parts.flat(index)?));
            }
        }
        // Mapper has one type for both kinds. It is a line if it has one and no area.
        let is_line = |part: &FilePart| match part {
            Component::Public(index) => {
                index.map(|index| matches!(symbols[index], Symbol::Line(_)))
            }
            Component::Private(part) => Some(matches!(part, AreaOrLineSymbol::Line(_))),
        };
        let lines: Vec<usize> = flat
            .iter()
            .filter(|(_, parts)| are_all_lines(parts.iter().filter_map(is_line)))
            .map(|(index, _)| *index)
            .collect();
        for index in lines {
            symbols[index] = Symbol::CombinedLine(Box::new(CombinedSymbol {
                common: symbols[index].common().clone(),
                components: Vec::new(),
            }));
        }

        let mut symbol_set = Self::new(name);
        for symbol in symbols {
            let _id = symbol_set.add(symbol);
        }
        for (index, parts) in flat {
            // The names of the parts can only be given now that all symbols have one.
            let mut symbol = symbol_set.at(index).map(|symbol| symbol.value().clone());
            match &mut symbol {
                Some(Symbol::CombinedArea(combined)) => {
                    combined.components = symbol_set.components(parts, Some)?;
                }
                Some(Symbol::CombinedLine(combined)) => {
                    combined.components = symbol_set.components(parts, |part| match part {
                        AreaOrLineSymbol::Line(line) => Some(line),
                        AreaOrLineSymbol::Area(_) => None,
                    })?;
                }
                _ => (),
            }
            if let (Some(place), Some(symbol)) = (symbol_set.at_mut(index), symbol) {
                *place = symbol;
            }
        }
        Ok(symbol_set)
    }

    /// The components that `parts` of a file are. `private` gives those of its own.
    ///
    /// # Errors
    ///
    /// Returns an error if a part is of a kind the symbol may not contain.
    fn components<Id: Handle<Item = Symbol>, Private>(
        &self,
        parts: Vec<FilePart>,
        private: impl Fn(AreaOrLineSymbol) -> Option<Private>,
    ) -> Result<Vec<Component<Id, Private>>> {
        let parts = parts.into_iter().filter_map(|part| match part {
            Component::Public(None) => Some(Ok(Component::Public(None))),
            Component::Public(Some(index)) => self.at(index).map(|symbol| {
                let id = symbol.narrow();
                let id = id.ok_or_else(|| Error::ComponentKind(symbol.kind()))?;
                Ok(Component::Public(Some(id)))
            }),
            Component::Private(part) => private(part).map(|part| Ok(Component::Private(part))),
        });
        parts.collect()
    }

    /// Whether `symbol`, a combined symbol, is a combined line symbol once it is
    /// written and read back.
    pub(in crate::xml) fn reads_as_line(&self, symbol: &Symbol) -> bool {
        let public = self
            .symbols_of(symbol)
            .map(|(_, part)| matches!(part, Symbol::Line(_)));
        match symbol {
            Symbol::CombinedArea(combined) => {
                let private = combined.private_components();
                are_all_lines(
                    public.chain(private.map(|part| matches!(part, AreaOrLineSymbol::Line(_)))),
                )
            }
            Symbol::CombinedLine(combined) => {
                are_all_lines(public.chain(combined.private_components().map(|_| true)))
            }
            _ => false,
        }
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

/// Whether there is a part, and each `is_line`.
fn are_all_lines(is_line: impl IntoIterator<Item = bool>) -> bool {
    let mut parts = is_line.into_iter().peekable();
    parts.peek().is_some() && parts.all(|is_line| is_line)
}
