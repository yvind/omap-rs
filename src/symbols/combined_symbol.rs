use super::{AreaOrLineSymbol, LineSymbol, SymbolCommon};
use crate::{
    Code,
    colors::ColorId,
    references::References,
    symbols::{LinePathSymbolId, PathSymbolId, SymbolId, SymbolSet},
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

/// A symbol built from other symbols, public or private.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CombinedSymbol<Id, Private> {
    /// Common symbol properties.
    pub common: SymbolCommon,
    /// The components.
    /// Public components are added through [`SymbolSet::add_area_component`]
    /// and [`SymbolSet::add_line_component`], which reject any component that
    /// would make the definition cyclic.
    pub(crate) components: Vec<Component<Id, Private>>,
}

/// A combined area symbol: any path symbol public, an area or line private.
pub type CombinedAreaSymbol = CombinedSymbol<PathSymbolId, AreaOrLineSymbol>;

/// A combined line symbol: a line or combined line public, a line private.
///
/// Mapper has one type for both kinds of combined symbol. One with no
/// components, or only removed ones, reads back as a [`CombinedAreaSymbol`],
/// and its line objects as areas, unless another combined line symbol names it.
pub type CombinedLineSymbol = CombinedSymbol<LinePathSymbolId, LineSymbol>;

impl<Id: Copy + Into<SymbolId>, Private: References> CombinedSymbol<Id, Private> {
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

    /// The components, in order.
    pub fn components(&self) -> impl Iterator<Item = &Component<Id, Private>> {
        self.components.iter()
    }

    pub(crate) fn components_mut(&mut self) -> impl Iterator<Item = &mut Component<Id, Private>> {
        self.components.iter_mut()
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

    /// Removes and returns the component at `index`, keeping the order.
    pub fn remove_component(&mut self, index: usize) -> Option<Component<Id, Private>> {
        (index < self.components.len()).then(|| self.components.remove(index))
    }

    /// Removes and returns the component at `index`, moving the last one into
    /// its place.
    pub fn swap_remove_component(&mut self, index: usize) -> Option<Component<Id, Private>> {
        (index < self.components.len()).then(|| self.components.swap_remove(index))
    }

    pub(crate) fn push_component(&mut self, component: Component<Id, Private>) {
        self.components.push(component);
    }

    /// Get the display name of this combined symbol.
    pub fn name(&self) -> &str {
        &self.common.name
    }

    /// Get the number of components in this combined symbol.
    pub fn num_components(&self) -> usize {
        self.components.len()
    }

    /// Marks the symbol as a helper symbol.
    pub fn as_helper_symbol(mut self) -> Self {
        self.common.is_helper_symbol = true;
        self
    }

    /// Whether this symbol references `other`, directly or through a
    /// component, at any depth.
    ///
    /// Takes the [`SymbolSet`] that owns the public components. A component no
    /// longer in the set still counts, but not what it referenced.
    pub fn contains_symbol(&self, symbol_set: &SymbolSet, other: SymbolId) -> bool {
        self.public_components().any(|id| id.into() == other)
            || symbol_set
                .symbols_reached_by(self)
                .any(|(id, _)| id == other)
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
