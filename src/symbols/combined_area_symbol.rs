use super::{CombinedAreaSymbol, combined_symbol::smallest_nonzero};
use crate::symbols::{AreaOrLineSymbol, Symbol, SymbolSet};

impl CombinedAreaSymbol {
    /// The smallest nonzero minimum area (in paper mm²) of the area symbols
    /// this symbol reaches, at any depth. `0` if none has one.
    ///
    /// Takes the [`SymbolSet`] that owns the public components. A component no
    /// longer in the set contributes nothing.
    pub fn minimum_area(&self, symbol_set: &SymbolSet) -> f64 {
        let reached = symbol_set
            .symbols_reached_by(self)
            .map(|(_, symbol)| match symbol {
                Symbol::Area(area) => area.minimum_area.get(),
                Symbol::CombinedArea(combined) => combined.own_minimum_area(),
                _ => 0.,
            });
        smallest_nonzero(std::iter::once(self.own_minimum_area()).chain(reached))
    }

    /// The smallest nonzero minimum area of the private area components.
    fn own_minimum_area(&self) -> f64 {
        smallest_nonzero(
            self.private_components()
                .filter_map(|component| match component {
                    AreaOrLineSymbol::Area(area) => Some(area.minimum_area.get()),
                    AreaOrLineSymbol::Line(_) => None,
                }),
        )
    }
}
