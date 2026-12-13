use std::collections::HashSet;

use super::Symbol;
use crate::references::{Live, Reference, References};
use crate::{Changes, Code, Collection, Entry, Handle, Iter, Kind, Result, symbols::SymbolId};

/// The map's symbols, in file order.
///
/// The order is that of the symbols in Mapper's symbol pane. A [`SymbolId`]
/// keeps naming the same symbol across [`SymbolSet::sort`], and stops
/// resolving once that symbol is removed.
///
/// A typed handle returns its symbol's own type:
///
/// ```
/// # use omap::{Code, symbols::{LineSymbol, SymbolSet}};
/// let mut symbol_set = SymbolSet::new("Custom");
/// let line = symbol_set.add(LineSymbol::new(Code::new(101, 0, 0), "Contour"));
/// let contour: &LineSymbol = symbol_set.get(line).expect("was just added");
/// # let _ = contour;
/// ```
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SymbolSet {
    /// The name, such as `ISOM 2017-2`.
    pub name: String,
    pub(crate) symbols: Collection<SymbolId>,
}

impl SymbolSet {
    /// An empty symbol set.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            symbols: Collection::default(),
        }
    }

    /// The number of symbols.
    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    /// Whether there are no symbols.
    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }

    /// Whether this set issued `id`, even if the symbol was since removed.
    pub(crate) fn issued(&self, id: SymbolId) -> bool {
        self.symbols.issued(id)
    }

    /// Whether `id` names a symbol here of its kind.
    pub fn contains<I: Handle<Item = Symbol>>(&self, id: I) -> bool {
        self.symbols.contains(id)
    }

    /// The position of `id`'s symbol, or `None` if it was removed.
    pub fn position(&self, id: impl Handle<Item = Symbol>) -> Option<usize> {
        self.symbols.position(id)
    }

    /// The symbol at `position`.
    pub fn at(&self, position: usize) -> Option<Entry<'_, SymbolId, Symbol>> {
        self.symbols.at(position)
    }

    /// The symbol at `position`, to change.
    pub fn at_mut(&mut self, position: usize) -> Option<&mut Symbol> {
        self.symbols.at_mut(position)
    }

    /// Adds a symbol at the end and returns its typed handle.
    pub fn add<S: Kind>(&mut self, symbol: S) -> S::Id
    where
        S::Id: Handle<Item = Symbol>,
    {
        self.symbols.push(symbol)
    }

    /// Inserts a symbol at `position`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::PositionOutOfRange`] if `position > self.len()`.
    pub fn insert<S: Kind>(&mut self, position: usize, symbol: S) -> Result<S::Id>
    where
        S::Id: Handle<Item = Symbol>,
    {
        self.symbols.insert(position, symbol)
    }

    /// Swaps the symbols at two positions.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::PositionOutOfRange`] if either position is past the
    /// end.
    pub fn swap(&mut self, first: usize, second: usize) -> Result<()> {
        self.symbols.swap(first, second)
    }

    /// The symbol `id` names, or `None` if it was removed.
    pub fn get<I: Handle<Item = Symbol>>(&self, id: I) -> Option<&I::Target> {
        self.symbols.get(id)
    }

    /// `id` as a handle of type `I`, or `None` if its symbol was removed or is
    /// of a kind `I` cannot name.
    ///
    /// ```
    /// # use omap::{Code, symbols::{LinePathSymbolId, LineSymbol, SymbolId, SymbolSet}};
    /// let mut symbol_set = SymbolSet::new("Custom");
    /// let any = SymbolId::from(symbol_set.add(LineSymbol::new(Code::new(101, 0, 0), "Contour")));
    /// let line: Option<LinePathSymbolId> = symbol_set.narrow(any);
    /// assert!(line.is_some());
    /// ```
    pub fn narrow<I: Handle<Item = Symbol>>(&self, id: impl Handle<Item = Symbol>) -> Option<I> {
        self.symbols.narrow(id)
    }

    /// The symbol `id` names, to change.
    ///
    /// If its kind is changed, handles that cannot name the new kind no longer
    /// resolve.
    pub fn get_mut<I: Handle<Item = Symbol>>(&mut self, id: I) -> Option<&mut I::Target> {
        self.symbols.get_mut(id)
    }

    /// Replaces `id`'s symbol and returns the old one. With a typed handle the new
    /// one is of the same kind. With a [`SymbolId`] the kind may change, as with
    /// [`Self::get_mut`].
    /// Objects using the symbol use the new one.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::NotFound`] if `id` names no symbol here.
    pub fn replace<S: Kind>(&mut self, id: S::Id, symbol: S) -> Result<S>
    where
        S::Id: Handle<Item = Symbol>,
    {
        self.symbols.replace(id, symbol)
    }

    /// Removes and returns `id`'s symbol. Objects that use it keep a handle
    /// that no longer resolves.
    pub fn remove(&mut self, id: impl Handle<Item = Symbol>) -> Option<Symbol> {
        self.symbols.remove(id)
    }

    /// Every symbol with its handle.
    pub fn iter(&self) -> Iter<'_, SymbolId> {
        self.symbols.iter()
    }

    /// Which symbols changed here since `base`, an earlier clone of these
    /// symbols. See [`Changes`]. The set's name is not compared.
    pub fn changes_since(&self, base: &Self) -> Changes<SymbolId> {
        self.symbols.changes_since(&base.symbols)
    }

    /// Every symbol.
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Symbol> + ExactSizeIterator + Clone {
        self.symbols.values()
    }

    /// Every symbol, to change.
    pub fn values_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = &mut Symbol> + ExactSizeIterator {
        self.symbols.values_mut()
    }

    /// Every symbol that `matches`, to change.
    pub fn filter_mut(
        &mut self,
        matches: impl Fn(Entry<'_, SymbolId, Symbol>) -> bool,
    ) -> impl Iterator<Item = &mut Symbol> {
        self.symbols.filter_mut(matches)
    }

    /// Removes and returns every symbol that `matches`.
    pub fn remove_where(
        &mut self,
        matches: impl Fn(Entry<'_, SymbolId, Symbol>) -> bool,
    ) -> Vec<Symbol> {
        self.symbols.remove_where(matches)
    }

    /// Every symbol of type `S` with its typed handle.
    pub fn iter_of<S: Kind>(&self) -> impl Iterator<Item = Entry<'_, S::Id, S>>
    where
        S::Id: Handle<Item = Symbol>,
    {
        self.symbols.iter_of()
    }

    /// The first symbol with this [`Code`].
    pub fn find_by_code(&self, code: Code) -> Option<Entry<'_, SymbolId, Symbol>> {
        self.iter().find(|symbol| symbol.common().code == code)
    }

    /// The first symbol with this name.
    pub fn find_by_name(&self, name: &str) -> Option<Entry<'_, SymbolId, Symbol>> {
        self.iter().find(|symbol| symbol.common().name == name)
    }

    /// Sorts the symbols by [`Code`].
    pub fn sort(&mut self) {
        self.symbols.sort_by_key(|symbol| symbol.common().code);
    }
}

/// An order of the symbols in which each comes after its own components, or
/// `None` if a symbol contains itself. `components` has those of each symbol, and
/// `index_of` gives the index of a component, which must be in range.
pub(crate) fn components_first<T>(
    components: &[Vec<T>],
    index_of: impl Fn(&T) -> usize,
) -> Option<Vec<usize>> {
    let mut named_by = vec![Vec::new(); components.len()];
    let mut missing = vec![0; components.len()];
    for (index, component) in components.iter().enumerate() {
        for component in component {
            named_by[index_of(component)].push(index);
            missing[index] += 1;
        }
    }
    let mut order: Vec<usize> = (0..missing.len()).filter(|&i| missing[i] == 0).collect();
    let mut next = 0;
    while let Some(&index) = order.get(next) {
        for &combined in &named_by[index] {
            missing[combined] -= 1;
            if missing[combined] == 0 {
                order.push(combined);
            }
        }
        next += 1;
    }
    (order.len() == components.len()).then_some(order)
}

/// The symbols a value reaches through public combined-symbol components, at
/// any depth.
///
/// Each symbol comes once, however many paths lead to it, so the walk ends
/// even if the components form a cycle. Components come in order, each before
/// its own components. A component no longer in the set is
/// skipped.
pub(crate) struct Reached<'a> {
    symbols: &'a Collection<SymbolId>,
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
            let Some(symbol) = self.symbols.get(id) else {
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
        if let Reference::Symbol(id, _) = reference {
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
            symbols: &self.symbols,
            pending,
            visited: HashSet::new(),
        }
    }

    /// The position of the first combined symbol that contains itself.
    pub(crate) fn first_cycle(&self) -> Option<usize> {
        // Without a cycle this takes no longer for a long chain of symbols.
        let components: Vec<Vec<usize>> = self
            .values()
            .map(|symbol| {
                let mut components = Vec::new();
                push_public_components(symbol, &mut components);
                components
                    .into_iter()
                    .filter_map(|id| self.position(id))
                    .collect()
            })
            .collect();
        if components_first(&components, |&index| index).is_some() {
            return None;
        }
        self.iter().position(|symbol| {
            self.symbols_reached_by(symbol.value())
                .any(|(id, _)| id == symbol.id())
        })
    }

    /// Removes references to missing colors and symbols.
    pub(crate) fn prune(&mut self, live: &Live) {
        for symbol in self.symbols.filter_mut(|symbol| symbol.dangles(live)) {
            symbol.prune(live);
        }
    }
}

impl<'a> IntoIterator for &'a SymbolSet {
    type Item = Entry<'a, SymbolId, Symbol>;
    type IntoIter = Iter<'a, SymbolId>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::SymbolSet;
    use crate::{
        Code, NonNegativeF64,
        symbols::{
            AreaOrLineSymbol, AreaSymbol, CombinedAreaSymbol, LinePathSymbolId, LineSymbol,
            PointSymbol, PointSymbolId, SymbolId,
        },
    };

    use crate::symbols::{CombinedLineSymbol, CombinedLineSymbolId, Component, Symbol};

    /// A combined line symbol named `name` made of `components`.
    fn combined(name: &str, components: &[LinePathSymbolId]) -> CombinedLineSymbol {
        components.iter().fold(
            CombinedLineSymbol::new(Code::default(), name),
            |symbol, &id| symbol.with_component(Component::Public(Some(id))),
        )
    }

    /// `a` contains `b`, and `b` was changed to contain `a`.
    fn cycle() -> (SymbolSet, CombinedLineSymbolId) {
        let mut set = SymbolSet::new("cycle");
        let line = set.add(line_of_length(2.));
        let b = set.add(combined("b", &[line.into()]));
        let a = set.add(combined("a", &[b.into()]));
        set.get_mut(b)
            .expect("resolves")
            .components
            .push(Component::Public(Some(a.into())));
        (set, a)
    }

    /// A line symbol with this minimum length.
    fn line_of_length(length: f64) -> LineSymbol {
        let mut line = LineSymbol::new(Code::default(), "line");
        line.minimum_length = NonNegativeF64::try_from(length).expect("non-negative");
        line
    }

    #[test]
    fn walking_a_cycle_ends_with_the_right_answers() {
        let (mut set, a) = cycle();
        // A symbol outside the cycle, so the search walks all of it.
        let elsewhere = SymbolId::from(set.add(LineSymbol::new(Code::default(), "elsewhere")));
        let symbol = set.get(a).expect("resolves");

        assert!(!symbol.contains_symbol(&set, elsewhere));
        assert!(
            symbol.contains_symbol(&set, SymbolId::from(a)),
            "a reaches itself"
        );
        assert!((symbol.minimum_length(&set) - 2.).abs() < f64::EPSILON);
    }

    #[test]
    fn the_minimum_length_is_the_smallest_reached_at_any_depth() {
        let mut set = SymbolSet::new("nested");
        let short = set.add(line_of_length(2.));
        let long = set.add(line_of_length(5.));
        let inner = set.add(combined("inner", &[short.into()]));
        let mut outer = combined("outer", &[long.into(), inner.into()]);
        outer
            .components
            .push(Component::Private(line_of_length(3.)));
        let outer = set.add(outer);

        let length = set.get(outer).expect("resolves").minimum_length(&set);

        assert!((length - 2.).abs() < f64::EPSILON, "{length}");
    }

    #[test]
    fn the_minimum_area_is_the_smallest_reached_at_any_depth() {
        let area_of = |area: f64| {
            AreaSymbol::new(Code::default(), "area")
                .with_minimum_area(NonNegativeF64::try_from(area).expect("non-negative"))
        };
        let mut set = SymbolSet::new("nested");
        let large = set.add(area_of(9.));
        let small = set.add(area_of(4.));
        let line = set.add(line_of_length(1.));
        let inner = set.add(
            CombinedAreaSymbol::new(Code::default(), "inner")
                .with_component(Component::Public(Some(small.into())))
                .with_component(Component::Public(Some(line.into()))),
        );
        let outer = set.add(
            CombinedAreaSymbol::new(Code::default(), "outer")
                .with_component(Component::Public(Some(large.into())))
                .with_component(Component::Public(Some(inner.into())))
                .with_component(Component::Private(AreaOrLineSymbol::Area(area_of(6.)))),
        );

        let area = set.get(outer).expect("resolves").minimum_area(&set);

        assert!((area - 4.).abs() < f64::EPSILON, "{area}");
    }

    #[test]
    fn reaching_a_symbol_by_two_paths_is_no_cycle() {
        let mut set = SymbolSet::new("diamond");
        let line = set.add(line_of_length(4.));
        let shared = set.add(combined("shared", &[line.into()]));
        let left = set.add(combined("left", &[shared.into()]));
        let right = set.add(combined("right", &[shared.into()]));
        let top = set.add(combined("top", &[left.into(), right.into()]));
        let symbol = set.get(top).expect("resolves");

        assert!(symbol.contains_symbol(&set, SymbolId::from(line)));
        assert!((symbol.minimum_length(&set) - 4.).abs() < f64::EPSILON);
    }

    fn set() -> (SymbolSet, crate::symbols::LineSymbolId, PointSymbolId) {
        let mut symbol_set = SymbolSet::new("test");
        let line = symbol_set.add(LineSymbol::new(Code::new(101, 0, 0), "contour"));
        let point = symbol_set.add(PointSymbol::new(Code::new(115, 0, 0), "knoll"));
        (symbol_set, line, point)
    }

    #[test]
    fn a_handle_resolves_to_the_type_of_its_kind() {
        let (symbol_set, line, point) = set();
        let contour: &LineSymbol = symbol_set.get(line).expect("was added");
        assert_eq!(contour.common.name, "contour");

        let any = symbol_set.get(SymbolId::from(point)).expect("was added");
        assert_eq!(any.common().name, "knoll");

        let path = LinePathSymbolId::from(line);
        assert!(symbol_set.get(path).is_some());
        assert!(symbol_set.contains(path));
    }

    #[test]
    fn a_handle_to_several_kinds_changes_the_symbol() {
        let (mut symbol_set, line, _) = set();
        let symbol = symbol_set.get_mut(SymbolId::from(line)).expect("was added");
        assert!(matches!(symbol, Symbol::Line(_)));
        symbol.common_mut().name = "index contour".to_owned();

        let contour = symbol_set.get(line).expect("was added");
        assert_eq!(contour.common.name, "index contour");
    }

    #[test]
    fn replace_keeps_the_handle_and_the_position() {
        let (mut symbol_set, line, point) = set();
        let old = symbol_set
            .replace(line, LineSymbol::new(Code::new(102, 0, 0), "index contour"))
            .expect("the symbol is in the set");
        assert_eq!(old.common.name, "contour");

        let order: Vec<SymbolId> = symbol_set.iter().map(|symbol| symbol.id()).collect();
        assert_eq!(order, [SymbolId::from(line), SymbolId::from(point)]);
        let new = symbol_set.get(line).expect("still resolves");
        assert_eq!(new.common.name, "index contour");
    }

    #[test]
    fn iter_of_yields_only_that_type_with_typed_handles() {
        let (symbol_set, _, point) = set();
        let points: Vec<_> = symbol_set
            .iter_of::<PointSymbol>()
            .map(|symbol| symbol.id())
            .collect();
        assert_eq!(points, [point]);
    }

    #[test]
    fn get_mut_through_a_wrong_or_foreign_handle_copies_nothing() {
        let (mut symbol_set, line, _) = set();
        let copy = symbol_set.clone();
        use crate::collection::sealed::RawHandle as _;
        let wrong_kind = PointSymbolId::from_key(line.key());
        let foreign: PointSymbolId =
            SymbolSet::new("other").add(PointSymbol::new(Code::default(), "foreign"));

        assert!(symbol_set.get_mut(wrong_kind).is_none());
        assert!(symbol_set.get_mut(foreign).is_none());
        assert!(std::ptr::eq(
            symbol_set.get(line).expect("was added"),
            copy.get(line).expect("was added"),
        ));
    }
}
