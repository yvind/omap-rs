use super::{CombinedAreaSymbol, combined_symbol::smallest_nonzero};
use crate::symbols::{AreaOrLineSymbol, Symbol, SymbolSet};

impl CombinedAreaSymbol {
    /// The smallest nonzero minimum area (in paper mm²) of the area symbols
    /// this symbol is made of. `0` if none has one.
    ///
    /// Takes the [`SymbolSet`] that owns the public components. A component no
    /// longer in the set contributes nothing.
    pub fn minimum_area(&self, symbol_set: &SymbolSet) -> f64 {
        let public = self.public_components().map(|id| match symbol_set.get(id) {
            Some(Symbol::Area(area)) => area.minimum_area.get(),
            _ => 0.,
        });
        let private = self.private_components().map(|component| match component {
            AreaOrLineSymbol::Area(area) => area.minimum_area.get(),
            AreaOrLineSymbol::Line(_) => 0.,
        });
        smallest_nonzero(public.chain(private))
    }
}
