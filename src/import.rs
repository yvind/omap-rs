//! Copying symbols and objects from another map, with what they refer to.

use std::collections::{HashMap, HashSet};

use crate::{
    Handle, Omap,
    collection::sealed::RawHandle,
    colors::{Color, ColorId, ColorKind},
    objects::ObjectId,
    references::{References as _, Rewrite, own_colors, own_symbols},
    symbols::{Symbol, SymbolId},
};

/// What colors and symbols of another map are in this one.
#[derive(Default)]
struct Imported {
    colors: HashMap<ColorId, ColorId>,
    symbols: HashMap<SymbolId, SymbolId>,
}

impl Rewrite for Imported {
    fn color<I: RawHandle<Item = Color>>(&self, id: I) -> Option<I> {
        Some(I::from_key(
            self.colors.get(&ColorId::from_key(id.key()))?.key(),
        ))
    }

    fn symbol<I: RawHandle<Item = Symbol>>(&self, id: I) -> Option<I> {
        Some(I::from_key(
            self.symbols.get(&SymbolId::from_key(id.key()))?.key(),
        ))
    }
}

impl Omap {
    /// Copies the symbols `ids` name in `from` to this map, with their colors
    /// and the symbols they are made of. Returns a handle here for each of `ids`,
    /// or `None` for one that names nothing in `from`.
    ///
    /// Colors and symbols this map already has are used as they are, so
    /// importing a symbol twice gives the same handle. A symbol is the same if
    /// everything but whether it is hidden or protected is. New symbols are
    /// added at the end. A new color goes right above every color of this map
    /// that is below it in `from`, or at the end if there is none.
    ///
    /// ```
    /// # use omap::{Code, Omap, symbols::LineSymbol};
    /// # use std::num::NonZeroU32;
    /// # let scale = NonZeroU32::new(15_000).expect("nonzero");
    /// let mut other = Omap::new(scale);
    /// let contour = other
    ///     .symbol_set
    ///     .add(LineSymbol::new(Code::new(101, 0, 0), "Contour"));
    ///
    /// let mut map = Omap::new(scale);
    /// let here = map.import_symbols(&other, [contour]);
    /// let contour = here[0].expect("it is in `other`");
    /// assert!(map.symbol_set.contains(contour));
    /// ```
    pub fn import_symbols<I: Handle<Item = Symbol>>(
        &mut self,
        from: &Self,
        ids: impl IntoIterator<Item = I>,
    ) -> Vec<Option<I>> {
        let ids: Vec<_> = ids
            .into_iter()
            .map(|id| from.symbol_set.contains(id).then_some(id))
            .collect();
        let symbols = ids.iter().flatten().map(|id| SymbolId::from_key(id.key()));
        let imported = self.import_with_what_they_use(from, symbols.collect());
        ids.into_iter().map(|id| imported.symbol(id?)).collect()
    }

    /// Copies objects from another map to the current part, with their
    /// symbols as in [`Self::import_symbols`]. Returns their handles here, in
    /// the order of `ids`. A handle that names nothing in `from` is skipped.
    ///
    /// The objects keep their coordinates on paper. To keep their place on the
    /// ground, reproject a copy of the other map first:
    ///
    /// ```
    /// # use omap::Omap;
    /// # fn import(map: &mut Omap, other: &Omap) -> omap::Result<()> {
    /// let mut other = other.clone();
    /// other.reproject(map.geo_referencing.clone())?;
    /// let ids = other.objects.iter().map(|object| object.id());
    /// let imported = map.import_objects(&other, ids);
    /// # assert_eq!(imported.len(), other.objects.len());
    /// # Ok(())
    /// # }
    /// # let empty = |scale| Omap::new(std::num::NonZeroU32::new(scale).expect("nonzero"));
    /// # import(&mut empty(15_000), &empty(10_000)).expect("both are local");
    /// ```
    pub fn import_objects(
        &mut self,
        from: &Self,
        ids: impl IntoIterator<Item = ObjectId>,
    ) -> Vec<ObjectId> {
        let objects: Vec<_> = ids
            .into_iter()
            .filter_map(|id| from.objects.get(id))
            .collect();
        let symbols = objects
            .iter()
            .filter_map(|object| object.symbol())
            .collect();
        let imported = self.import_with_what_they_use(from, symbols);

        objects
            .into_iter()
            .map(|object| {
                let mut object = object.clone();
                object.rewrite(&imported);
                self.add_object(object)
            })
            .collect()
    }

    /// Makes sure this map has `symbols` of `from`, and what they refer to.
    fn import_with_what_they_use(
        &mut self,
        from: &Self,
        mut symbols: HashSet<SymbolId>,
    ) -> Imported {
        let components: Vec<_> = symbols
            .iter()
            .filter_map(|&id| from.symbol_set.get(id))
            .flat_map(|symbol| from.symbol_set.symbols_reached_by(symbol))
            .map(|(id, _)| id)
            .collect();
        symbols.extend(components);

        let colors = symbols
            .iter()
            .filter_map(|&id| from.symbol_set.get(id))
            .flat_map(own_colors)
            .collect();
        let mut imported = Imported::default();
        self.import_colors(from, colors, &mut imported);

        // In the order of `from`, but each after its components.
        let mut visited = HashSet::new();
        for symbol in &from.symbol_set {
            if symbols.contains(&symbol.id()) {
                self.import_with_components(from, symbol.id(), &mut visited, &mut imported);
            }
        }
        imported
    }

    /// Imports a symbol after its components, unless it was `visited`. The
    /// component that makes a symbol contain itself is dropped.
    fn import_with_components(
        &mut self,
        from: &Self,
        id: SymbolId,
        visited: &mut HashSet<SymbolId>,
        imported: &mut Imported,
    ) {
        // What is left to do, the last first: a symbol, and whether its components
        // are done. There can be a long chain of them.
        let mut pending = vec![(id, false)];
        while let Some((id, components_are_done)) = pending.pop() {
            let Some(symbol) = from.symbol_set.get(id) else {
                continue;
            };
            if components_are_done {
                self.import_one(id, symbol, imported);
            } else if visited.insert(id) {
                pending.push((id, true));
                let components = own_symbols(symbol, &from.symbol_set).into_iter().rev();
                pending.extend(components.map(|component| (component, false)));
            }
        }
    }

    /// Imports a symbol whose components and colors are `imported`.
    fn import_one(&mut self, id: SymbolId, symbol: &Symbol, imported: &mut Imported) {
        let mut symbol = symbol.clone();
        symbol.rewrite(imported);
        // In a clone, the symbol itself comes before others like it.
        let itself = self
            .symbol_set
            .get(id)
            .is_some_and(|existing| is_same_symbol(existing, &symbol));
        let existing = itself.then_some(id).or_else(|| {
            self.symbol_set
                .iter()
                .find(|existing| is_same_symbol(existing, &symbol))
                .map(|existing| existing.id())
        });
        let here = existing.unwrap_or_else(|| self.symbol_set.add(symbol));
        let _new = imported.symbols.insert(id, here);
    }

    /// Makes sure this map has `colors` of `from`, and the spot colors they
    /// mix. Colors that both maps have are noted even if not in `colors`, as
    /// new colors are placed by them.
    fn import_colors(
        &mut self,
        from: &Self,
        mut colors: HashSet<ColorId>,
        imported: &mut Imported,
    ) {
        let mixed_in: Vec<ColorId> = colors
            .iter()
            .filter_map(|&id| from.color_set.get(id))
            .flat_map(own_colors)
            .collect();
        colors.extend(mixed_in);

        // Spot colors first, as a mixed color is made of what they became.
        let kinds = [ColorKind::Spot, ColorKind::Mixed];
        for kind in kinds {
            self.find_colors(from, kind, imported);
        }
        for kind in kinds {
            // From the lowest, so each is placed by the ones below it.
            for entry in from.color_set.iter().rev() {
                let id = entry.id();
                if entry.kind() != kind
                    || !colors.contains(&id)
                    || imported.colors.contains_key(&id)
                {
                    continue;
                }
                let mut color = entry.value().clone();
                color.rewrite(imported);
                let position = self.position_above_lower(from, id, imported);
                let Ok(here) = self.color_set.insert(position, color) else {
                    unreachable!("the position of a color, or the end, is in range")
                };
                let _new = imported.colors.insert(id, here);
            }
        }
    }

    /// Notes the colors of this kind that both maps have.
    fn find_colors(&self, from: &Self, kind: ColorKind, imported: &mut Imported) {
        // Equal colors are matched one to one while there are enough of them, so
        // that importing twice finds what was added the first time.
        let mut taken = HashSet::new();
        for entry in from.color_set.iter().filter(|color| color.kind() == kind) {
            let is_missing =
                |id: &ColorId| from.color_set.contains(*id) && !imported.colors.contains_key(id);
            if own_colors(entry.value()).iter().any(is_missing) {
                continue;
            }
            let mut color = entry.value().clone();
            color.rewrite(imported);
            let equal: Vec<ColorId> = self
                .color_set
                .iter()
                .filter(|existing| *existing.value() == color)
                .map(|existing| existing.id())
                .collect();
            let here = equal
                .iter()
                .find(|&&id| id == entry.id())
                .or_else(|| equal.iter().find(|id| !taken.contains(*id)))
                .or_else(|| equal.first());
            if let Some(&here) = here {
                let _is_new = taken.insert(here);
                let _new = imported.colors.insert(entry.id(), here);
            }
        }
    }

    /// The position right above the colors that are below `id` in `from`.
    fn position_above_lower(&self, from: &Self, id: ColorId, imported: &Imported) -> usize {
        from.color_set
            .iter()
            .rev()
            .take_while(|color| color.id() != id)
            .filter_map(|color| self.color_set.position(imported.color(color.id())?))
            .min()
            .unwrap_or(self.color_set.len())
    }
}

/// Whether the two are the same symbol. As in Mapper, whether they are hidden
/// or protected makes no difference.
fn is_same_symbol(a: &Symbol, b: &Symbol) -> bool {
    if a.code() != b.code() || a.name() != b.name() {
        return false;
    }
    let mut b = b.clone();
    b.common_mut().is_hidden = a.common().is_hidden;
    b.common_mut().is_protected = a.common().is_protected;
    *a == b
}
