//! Combined symbols and their components.

use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, Event};

use super::UnresolvedComponent;
use crate::colors::ColorSet;
use crate::references::References;
use crate::symbols::{
    AreaOrLineSymbol, CombinedAreaSymbol, CombinedLineSymbol, CombinedSymbol, Component,
    LineSymbol, PathSymbolId, Symbol, SymbolCommon, SymbolId, SymbolSet,
};
use crate::xml::colors::FileColors;
use crate::xml::reader::{XmlReader, attr};
use crate::xml::{Error, Result};

/// A private component, as the format writes it.
pub(in crate::xml) trait PrivatePart {
    fn write_part<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        color_set: &ColorSet,
    ) -> Result<()>;
}

impl PrivatePart for AreaOrLineSymbol {
    fn write_part<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        color_set: &ColorSet,
    ) -> Result<()> {
        match self {
            Self::Area(symbol) => symbol.write(writer, color_set),
            Self::Line(symbol) => symbol.write(writer, color_set),
        }
    }
}

impl PrivatePart for LineSymbol {
    fn write_part<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        color_set: &ColorSet,
    ) -> Result<()> {
        self.write(writer, color_set)
    }
}

impl<Id: Copy + Into<SymbolId>, Private: References> CombinedSymbol<Id, Private> {
    pub(in crate::xml) fn write_body<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_set: &SymbolSet,
        color_set: &ColorSet,
    ) -> Result<()>
    where
        Private: PrivatePart,
    {
        let mut cs = BytesStart::new("combined_symbol");
        cs.push_attribute(("parts", self.num_components().to_string().as_str()));
        writer.write_event(Event::Start(cs))?;

        for component in self.components() {
            match component {
                Component::Public(id) => {
                    let sym_index = symbol_set.file_index(*id);
                    writer.write_event(Event::Empty(
                        BytesStart::new("part")
                            .with_attributes([("symbol", sym_index.to_string().as_str())]),
                    ))?;
                }
                Component::Private(symbol) => {
                    writer.write_event(Event::Start(
                        BytesStart::new("part").with_attributes([("private", "true")]),
                    ))?;
                    symbol.write_part(writer, color_set)?;
                    writer.write_event(Event::End(BytesEnd::new("part")))?;
                }
            }
        }

        writer.write_event(Event::End(BytesEnd::new("combined_symbol")))?;
        Ok(())
    }
}

impl CombinedAreaSymbol {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        colors: &FileColors,
        mut common: SymbolCommon,
    ) -> Result<(Self, Vec<UnresolvedComponent>)> {
        let mut components: Vec<Component<PathSymbolId, AreaOrLineSymbol>> = Vec::new();
        let mut unresolved = Vec::new();
        reader.children("symbol", |reader, name, element| {
            match name {
                "description" => common.description = reader.text()?,
                "part" if attr(element, "private")?.unwrap_or(false) => {
                    components.push(Component::Private(parse_private(reader, colors)?));
                }
                "part" => {
                    // Mapper writes -1 for a component whose symbol is gone;
                    // it stays an empty component in its place.
                    let index = attr::<i32>(element, "symbol")?.unwrap_or(-1);
                    if let Ok(file_index) = usize::try_from(index) {
                        unresolved.push(UnresolvedComponent {
                            position: components.len(),
                            file_index,
                        });
                    }
                    components.push(Component::Public(None));
                }
                "icon" => common.custom_icon = attr(element, "src")?,
                _ => (),
            }
            Ok(())
        })?;
        Ok((Self { common, components }, unresolved))
    }

    /// Whether a private component is an area, which a line symbol cannot hold.
    pub(in crate::xml) fn has_private_area(&self) -> bool {
        self.private_components()
            .any(|component| matches!(component, AreaOrLineSymbol::Area(_)))
    }

    /// This symbol, read from a file, as a combined line symbol. It must have no
    /// private area. Public components are not resolved yet, so only their places
    /// carry over.
    pub(in crate::xml) fn into_line(self) -> CombinedLineSymbol {
        let Self { common, components } = self;
        let components = components
            .into_iter()
            .filter_map(|component| match component {
                Component::Private(AreaOrLineSymbol::Line(line)) => Some(Component::Private(line)),
                Component::Private(AreaOrLineSymbol::Area(_)) => None,
                Component::Public(_) => Some(Component::Public(None)),
            })
            .collect();
        CombinedLineSymbol { common, components }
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
