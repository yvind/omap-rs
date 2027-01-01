use super::{AreaOrLineSymbol, LineSymbol, SymbolCommon};
use crate::{
    Code, Handle,
    colors::ColorId,
    references::References,
    symbols::{LineSymbolId, PathSymbolId, Symbol, SymbolId, SymbolSet},
};

/// A component of a combined symbol: a reference to a symbol in the set, or
/// a symbol of its own.
///
/// `Id` is the handle a public component holds, and `Private` the symbol a
/// private one is.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Component<Id, Private> {
    /// A reference to another symbol in the symbol set.
    ///
    /// `None` is a component whose symbol is gone. It keeps its place among the
    /// components, as in Mapper.
    Public(Option<Id>),
    /// A symbol of this combined symbol's own.
    Private(Private),
}

/// A symbol built from line and area symbols, public or private, but not from other
/// combined symbols.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CombinedSymbol<Id, Private> {
    /// Common symbol properties.
    pub common: SymbolCommon,
    /// The components.
    pub components: Vec<Component<Id, Private>>,
}

/// A combined area symbol, made of areas and lines.
pub type CombinedAreaSymbol = CombinedSymbol<PathSymbolId, AreaOrLineSymbol>;

/// A combined line symbol, made of lines.
///
/// Mapper has one type for both kinds of combined symbol. One with no
/// components, or only removed ones, reads back as a [`CombinedAreaSymbol`],
/// and its line objects as areas.
pub type CombinedLineSymbol = CombinedSymbol<LineSymbolId, LineSymbol>;

impl<Id: Handle<Item = Symbol> + Into<SymbolId>, Private: References> CombinedSymbol<Id, Private> {
    /// Create a new empty combined symbol with the given code and name.
    pub fn new(code: Code, name: impl Into<String>) -> Self {
        Self {
            common: SymbolCommon {
                code,
                name: name.into(),
                ..Default::default()
            },
            components: Vec::new(),
        }
    }

    /// Adds a component at the end.
    pub fn with_component(mut self, component: Component<Id, Private>) -> Self {
        self.components.push(component);
        self
    }

    /// The symbols the public components name, skipping components whose
    /// symbol is gone.
    pub fn public_components(&self) -> impl Iterator<Item = Id> {
        self.components
            .iter()
            .filter_map(|component| match component {
                Component::Public(id) => *id,
                Component::Private(_) => None,
            })
    }

    /// The private components, in order.
    pub fn private_components(&self) -> impl Iterator<Item = &Private> {
        self.components
            .iter()
            .filter_map(|component| match component {
                Component::Private(private) => Some(private),
                Component::Public(_) => None,
            })
    }

    /// Get the display name of this combined symbol.
    pub fn name(&self) -> &str {
        &self.common.name
    }

    /// Marks the symbol as a helper symbol.
    pub fn as_helper_symbol(mut self) -> Self {
        self.common.is_helper_symbol = true;
        self
    }

    /// Whether `other` is a public component of this symbol, also if it is no longer
    /// in the set.
    pub fn contains_symbol(&self, other: SymbolId) -> bool {
        self.public_components().any(|id| id.into() == other)
    }

    /// Every color used in this symbol definition.
    ///
    /// Takes the [`SymbolSet`] that owns the public components. A component no
    /// longer in the set contributes no colors.
    pub fn colors(&self, symbol_set: &SymbolSet) -> Vec<ColorId> {
        crate::references::colors_through(self, symbol_set)
    }
}

/// The smallest of `values` above zero, or `0` if there is none.
pub(super) fn smallest_nonzero(values: impl Iterator<Item = f64>) -> f64 {
    values
        .filter(|value| *value > 0.)
        .reduce(f64::min)
        .unwrap_or(0.)
}
