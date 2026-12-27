use std::collections::HashSet;

use super::{Symbol, SymbolKey};
use crate::arena::Arena;
use crate::references::{Reference, References};
use crate::{
    Code, Error, Result,
    symbols::{
        AreaOrLineSymbol, AreaSymbol, CombinedAreaSymbol, CombinedAreaSymbolId, CombinedLineSymbol,
        CombinedLineSymbolId, Component, LinePathSymbolId, LineSymbol, PathSymbolId, PointSymbol,
        RectangleSymbol, SymbolId, SymbolRef, TextSymbol,
    },
};

/// A collection of symbols.
///
/// The order is that of the symbols in Mapper's symbol pane. A [`SymbolId`] is
/// independent of that: it keeps naming the same symbol across
/// [`SymbolSet::sort`], and stops resolving once that symbol is removed.
///
/// A [`SymbolId`] left over from a removed symbol names no symbol when the map is
/// written.
///
/// # A handle belongs to one set
///
/// Handles are slot keys, not pointers, so they carry no record of which set
/// minted them. Using one against a *different* [`SymbolSet`] is not caught:
/// it resolves to whatever occupies that slot, which is an unrelated symbol
/// rather than a `None`. Keep a handle with the [`crate::Omap`] it came from.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SymbolSet {
    pub(crate) symbols: Arena<Symbol, SymbolKey>,
    /// The name of the symbol set.
    pub name: String,
}

macro_rules! impl_typed_accessors {
    ($add:ident, $get:ident, $get_mut:ident, $iter:ident, $id:ident, $symbol:ident, $variant:ident) => {
        /// Add a symbol of this kind, returning the handle for that kind.
        ///
        /// The handle needs no narrowing conversion before it is given to an
        /// object, because the symbol's type already fixed its kind.
        pub fn $add(&mut self, symbol: $symbol) -> crate::symbols::$id {
            crate::symbols::$id(self.symbols.push(Symbol::$variant(Box::new(symbol))))
        }

        /// Get a symbol of this kind by its handle. Cannot return another kind.
        pub fn $get(&self, id: crate::symbols::$id) -> Option<&$symbol> {
            match self.symbols.get(id.0) {
                Some(Symbol::$variant(symbol)) => Some(symbol),
                _ => None,
            }
        }

        /// Mutably get a symbol of this kind by its handle.
        pub fn $get_mut(&mut self, id: crate::symbols::$id) -> Option<&mut $symbol> {
            match self.symbols.get_mut(id.0) {
                Some(Symbol::$variant(symbol)) => Some(symbol),
                _ => None,
            }
        }

        /// Iterate over only the symbols of this kind, with their handles.
        pub fn $iter(&self) -> impl Iterator<Item = (crate::symbols::$id, &$symbol)> {
            self.symbols
                .iter()
                .filter_map(|(raw, symbol)| match symbol {
                    Symbol::$variant(symbol) => Some((crate::symbols::$id(raw), &**symbol)),
                    _ => None,
                })
        }
    };
}

impl SymbolSet {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            symbols: Arena::new(),
            name: name.into(),
        }
    }

    /// Get the number of symbols in the [`SymbolSet`].
    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    /// Returns `true` if the symbol set contains no symbols.
    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }

    /// Returns `true` if `id` names a symbol still in this set.
    pub fn contains(&self, id: SymbolId) -> bool {
        self.symbols.contains(id.0)
    }

    /// Add a new symbol of a kind known only at run time.
    ///
    /// Prefer the per-kind adders, such as [`SymbolSet::add_point_symbol`],
    /// which return the handle for that kind and so need no narrowing.
    pub fn add_symbol(&mut self, symbol: impl Into<Symbol>) -> SymbolId {
        SymbolId(self.symbols.push(symbol.into()))
    }

    /// Resolve a handle, or `None` if it names a symbol no longer in this set.
    ///
    /// The result dereferences to the [`Symbol`] and narrows to a typed handle
    /// through [`SymbolRef`]'s `as_*` methods.
    pub fn get(&self, id: SymbolId) -> Option<SymbolRef<'_>> {
        Some(SymbolRef::new(id, self.symbols.get(id.0)?))
    }

    /// Mutably get a symbol by its handle.
    pub fn get_mut(&mut self, id: SymbolId) -> Option<&mut Symbol> {
        self.symbols.get_mut(id.0)
    }

    impl_typed_accessors!(
        add_point_symbol,
        point_symbol,
        point_symbol_mut,
        iter_point_symbols,
        PointSymbolId,
        PointSymbol,
        Point
    );
    impl_typed_accessors!(
        add_line_symbol,
        line_symbol,
        line_symbol_mut,
        iter_line_symbols,
        LineSymbolId,
        LineSymbol,
        Line
    );
    impl_typed_accessors!(
        add_area_symbol,
        area_symbol,
        area_symbol_mut,
        iter_area_symbols,
        AreaSymbolId,
        AreaSymbol,
        Area
    );
    impl_typed_accessors!(
        add_text_symbol,
        text_symbol,
        text_symbol_mut,
        iter_text_symbols,
        TextSymbolId,
        TextSymbol,
        Text
    );
    impl_typed_accessors!(
        add_combined_area_symbol,
        combined_area_symbol,
        combined_area_symbol_mut,
        iter_combined_area_symbols,
        CombinedAreaSymbolId,
        CombinedAreaSymbol,
        CombinedArea
    );
    impl_typed_accessors!(
        add_combined_line_symbol,
        combined_line_symbol,
        combined_line_symbol_mut,
        iter_combined_line_symbols,
        CombinedLineSymbolId,
        CombinedLineSymbol,
        CombinedLine
    );

    impl_typed_accessors!(
        add_rectangle_symbol,
        rectangle_symbol,
        rectangle_symbol_mut,
        iter_rectangle_symbols,
        RectangleSymbolId,
        RectangleSymbol,
        Rectangle
    );

    /// Remove and return the [`Symbol`] the handle names.
    pub fn remove(&mut self, id: SymbolId) -> Option<Symbol> {
        self.symbols.remove(id.0)
    }

    /// Remove and return the first [`Symbol`] with the given [`Code`].
    pub fn remove_by_code(&mut self, code: Code) -> Option<Symbol> {
        let index = self.values().position(|s| s.common().code == code)?;
        self.symbols.remove_at(index)
    }

    /// Remove and return the first [`Symbol`] with the given name.
    pub fn remove_by_name(&mut self, name: &str) -> Option<Symbol> {
        let index = self.values().position(|s| s.common().name == name)?;
        self.symbols.remove_at(index)
    }

    /// Find a symbol by its [`Code`]. The first match is returned.
    pub fn find_by_code(&self, code: Code) -> Option<SymbolRef<'_>> {
        self.iter().find(|symbol| symbol.common().code == code)
    }

    /// Find a symbol by its display name. The first match is returned.
    pub fn find_by_name(&self, name: &str) -> Option<SymbolRef<'_>> {
        self.iter().find(|symbol| symbol.common().name == name)
    }

    /// Find all symbols matching the given major component in the symbols' [`Code`]
    pub fn find_all_by_code_major_component(
        &self,
        major: u16,
    ) -> impl Iterator<Item = SymbolRef<'_>> {
        self.iter().filter(move |s| s.common().code.major == major)
    }

    /// Find all symbols matching the given major and minor component in the symbols' [`Code`]
    pub fn find_all_by_code_major_and_minor_component(
        &self,
        major: u16,
        minor: u16,
    ) -> impl Iterator<Item = SymbolRef<'_>> {
        self.iter()
            .filter(move |s| s.common().code.major == major && s.common().code.minor == minor)
    }

    /// Get the symbol at a position.
    pub fn find_at(&self, index: usize) -> Option<SymbolRef<'_>> {
        Some(SymbolRef::new(
            SymbolId(self.symbols.id_at(index)?),
            self.symbols.get_at(index)?,
        ))
    }

    /// Get the position of a symbol, or `None` if it is not in this set.
    pub fn index_of(&self, id: SymbolId) -> Option<usize> {
        self.symbols.position(id.0)
    }

    /// Iterate over the symbols and their handles, in order.
    pub fn iter(&self) -> impl Iterator<Item = SymbolRef<'_>> {
        self.symbols
            .iter()
            .map(|(raw, symbol)| SymbolRef::new(SymbolId(raw), symbol))
    }

    /// Iterate over the symbols in file order.
    pub fn values(&self) -> impl Iterator<Item = &Symbol> {
        self.symbols.values()
    }

    /// Mutably iterate over the symbols in file order.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Symbol> {
        self.symbols.values_mut()
    }

    /// Iterate over handles to every symbol, in file order.
    pub fn ids(&self) -> impl Iterator<Item = SymbolId> {
        self.iter().map(SymbolRef::id)
    }

    /// Sort the symbols by [`Code`]. Every handle stays valid.
    pub fn sort(&mut self) {
        self.symbols.sort_by_key(|symbol| symbol.common().code);
    }
}

/// The symbols a value reaches through public combined-symbol components, at
/// any depth.
///
/// Each symbol comes once, however many paths lead to it, so the walk ends
/// even if the components form a cycle. Components come in order, each before
/// its own components. A component no longer in the set is
/// skipped.
pub(crate) struct Reached<'a> {
    symbol_set: &'a SymbolSet,
    pending: Vec<SymbolId>,
    visited: HashSet<SymbolId>,
}

impl<'a> Iterator for Reached<'a> {
    type Item = (SymbolId, &'a Symbol);

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(id) = self.pending.pop() {
            if !self.visited.insert(id) {
                continue;
            }
            let Some(symbol) = self.symbol_set.symbols.get(id.0) else {
                continue;
            };
            push_public_components(symbol, &mut self.pending);
            return Some((id, symbol));
        }
        None
    }
}

/// Pushes every symbol `value` names through a public component, the first
/// one last, as they are taken from the end.
fn push_public_components(value: &impl References, pending: &mut Vec<SymbolId>) {
    let start = pending.len();
    value.references(&mut |reference| {
        if let Reference::Symbol(id) = reference {
            pending.push(id);
        }
    });
    pending[start..].reverse();
}

impl SymbolSet {
    /// The symbols `value` reaches through public combined-symbol components,
    /// at any depth. See [`Reached`].
    pub(crate) fn symbols_reached_by(&self, value: &impl References) -> Reached<'_> {
        let mut pending = Vec::new();
        push_public_components(value, &mut pending);
        Reached {
            symbol_set: self,
            pending,
            visited: HashSet::new(),
        }
    }
}

impl SymbolSet {
    /// Add a component to a combined area symbol.
    ///
    /// Cycle detection has to walk the whole set, which a `&mut` borrow of a
    /// single symbol cannot do, so the checked mutation lives here rather than
    /// on [`CombinedAreaSymbol`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::CyclicSymbolDefinition`] if the component would make
    /// the definition cyclic, or [`Error::SymbolConversionError`] if `target`
    /// does not name a combined area symbol in this set.
    pub fn add_area_component(
        &mut self,
        target: CombinedAreaSymbolId,
        component: Component<PathSymbolId, AreaOrLineSymbol>,
    ) -> Result<()> {
        if let Component::Public(Some(public)) = &component
            && self.would_cycle(target.into(), *public)
        {
            return Err(Error::CyclicSymbolDefinition);
        }
        self.combined_area_symbol_mut(target)
            .ok_or(Error::SymbolConversionError)?
            .push_component(component);
        Ok(())
    }

    /// Add a component to a combined line symbol.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CyclicSymbolDefinition`] if the component would make
    /// the definition cyclic, or [`Error::SymbolConversionError`] if `target`
    /// does not name a combined line symbol in this set.
    pub fn add_line_component(
        &mut self,
        target: CombinedLineSymbolId,
        component: Component<LinePathSymbolId, LineSymbol>,
    ) -> Result<()> {
        if let Component::Public(Some(public)) = &component
            && self.would_cycle(target.into(), (*public).into())
        {
            return Err(Error::CyclicSymbolDefinition);
        }
        self.combined_line_symbol_mut(target)
            .ok_or(Error::SymbolConversionError)?
            .push_component(component);
        Ok(())
    }

    /// Would adding `component` to `target` make the combined symbol
    /// definitions cyclic?
    ///
    /// One visited set, no raw pointers, no borrows, and no way to fail.
    pub fn would_cycle(&self, target: SymbolId, component: PathSymbolId) -> bool {
        let mut visited = HashSet::new();
        self.reaches(SymbolId::from(component), target, &mut visited)
    }

    fn reaches(&self, from: SymbolId, goal: SymbolId, visited: &mut HashSet<SymbolId>) -> bool {
        if from == goal {
            return true;
        }
        if !visited.insert(from) {
            return false;
        }
        let components: Vec<SymbolId> = match self.get(from).map(|symbol| symbol.symbol()) {
            Some(Symbol::CombinedArea(symbol)) => {
                symbol.public_components().map(Into::into).collect()
            }
            Some(Symbol::CombinedLine(symbol)) => {
                symbol.public_components().map(Into::into).collect()
            }
            _ => return false,
        };
        components
            .into_iter()
            .any(|next| self.reaches(next, goal, visited))
    }
}
