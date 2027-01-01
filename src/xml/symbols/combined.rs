//! Combined symbols and their components.

use quick_xml::Writer;

use crate::Handle;
use crate::references::References;
use crate::symbols::{
    AreaOrLineSymbol, CombinedAreaSymbol, CombinedSymbol, Component, Symbol, SymbolCommon,
    SymbolId, SymbolSet,
};
use crate::xml::colors::FileColors;
use crate::xml::nesting::MAX_NESTED_SYMBOLS;
use crate::xml::reader::{XmlReader, attr};
use crate::xml::tag::Tag;
use crate::xml::{Error, Result};

impl<Id: Handle<Item = Symbol> + Into<SymbolId>, Private: References> CombinedSymbol<Id, Private> {
    pub(in crate::xml) fn write_body<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_set: &SymbolSet,
        write_private: impl Fn(&Private, &mut Writer<W>) -> Result<()>,
    ) -> Result<()> {
        Tag::new("combined_symbol")
            .attr("parts", self.components.len())
            .content(writer, |writer| {
                for component in &self.components {
                    match component {
                        Component::Public(id) => Tag::new("part")
                            .attr("symbol", symbol_set.file_index(*id))
                            .empty(writer)?,
                        Component::Private(symbol) => Tag::new("part")
                            .attr("private", true)
                            .content(writer, |writer| write_private(symbol, writer))?,
                    }
                }
                Ok(())
            })
    }
}

impl CombinedAreaSymbol {
    /// Reads a combined symbol of either kind, without its parts, and those.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        colors: &FileColors,
        mut common: SymbolCommon,
    ) -> Result<(Self, Vec<FilePart>)> {
        let mut parts = Vec::new();
        reader.children("symbol", |reader, name, element| {
            match name {
                "description" => common.description = reader.text()?,
                "part" if attr(element, "private")?.unwrap_or(false) => {
                    parts.push(Component::Private(parse_private(reader, colors)?));
                }
                "part" => {
                    // Mapper writes -1 for a component whose symbol is gone;
                    // it stays an empty component in its place.
                    let index = attr::<i32>(element, "symbol")?.unwrap_or(-1);
                    parts.push(Component::Public(usize::try_from(index).ok()));
                }
                "icon" => common.custom_icon = attr(element, "src")?,
                _ => (),
            }
            Ok(())
        })?;
        let components = Vec::new();
        Ok((Self { common, components }, parts))
    }
}

/// A part of a combined symbol in the file. A public one is the index of a symbol.
pub(super) type FilePart = Component<usize, AreaOrLineSymbol>;

/// How many parts can be copied from one combined symbol to another in a file. Real
/// maps have a few. Without a limit, a small file could take all memory.
const MAX_COPIED_PARTS: usize = 100_000;

/// The parts of the symbols in a file, by the index of the symbol. Only combined
/// symbols have any.
pub(super) struct FileParts<'a> {
    symbols: &'a [Symbol],
    parts: &'a [Vec<FilePart>],
    copied: usize,
}

impl<'a> FileParts<'a> {
    pub(super) fn new(symbols: &'a [Symbol], parts: &'a [Vec<FilePart>]) -> Self {
        Self {
            symbols,
            parts,
            copied: 0,
        }
    }

    /// Whether a part of the symbol at `index` is a combined symbol.
    pub(super) fn is_nested(&self, index: usize) -> bool {
        self.parts[index].iter().any(|part| self.is_combined(part))
    }

    fn is_combined(&self, part: &FilePart) -> bool {
        matches!(part, Component::Public(Some(index))
            if matches!(self.symbols[*index], Symbol::CombinedArea(_)))
    }

    /// The parts of the symbol at `index`, with the parts of those that are combined
    /// symbols in their place.
    pub(super) fn flat(&mut self, index: usize) -> Result<Vec<FilePart>> {
        let mut parts = Vec::new();
        self.add_flat(index, &mut Vec::new(), &mut parts)?;
        Ok(parts)
    }

    /// Adds the parts of the symbol at `index` to `to`. `outer` has the symbols it is
    /// in.
    fn add_flat(
        &mut self,
        index: usize,
        outer: &mut Vec<usize>,
        to: &mut Vec<FilePart>,
    ) -> Result<()> {
        if outer.contains(&index) {
            return Err(crate::Error::Cycle.into());
        }
        if outer.len() == MAX_NESTED_SYMBOLS {
            return Err(Error::TooDeep);
        }
        let is_copied = !outer.is_empty();
        outer.push(index);
        let parts = self.parts;
        for part in &parts[index] {
            if is_copied {
                self.copied += 1;
                if self.copied > MAX_COPIED_PARTS {
                    return Err(Error::Malformed(
                        "combined symbols have too many parts".to_owned(),
                    ));
                }
            }
            match part {
                Component::Public(Some(inner)) if self.is_combined(part) => {
                    self.add_flat(*inner, outer, to)?;
                }
                Component::Public(None) if is_copied => (),
                part => to.push(part.clone()),
            }
        }
        let _index = outer.pop();
        Ok(())
    }
}

/// Reads the symbol in a `<part>` of its own.
fn parse_private<R: std::io::BufRead>(
    reader: &mut XmlReader<R>,
    colors: &FileColors,
) -> Result<AreaOrLineSymbol> {
    let mut symbol = None;
    reader.children("part", |reader, name, element| {
        if name == "symbol" {
            symbol = Some(match Symbol::parse(reader, element, colors)?.0 {
                Symbol::Line(line) => AreaOrLineSymbol::Line(*line),
                Symbol::Area(area) => AreaOrLineSymbol::Area(*area),
                other => return Err(Error::ComponentKind(other.kind())),
            });
        }
        Ok(())
    })?;
    symbol.ok_or(Error::MissingElement("symbol"))
}
