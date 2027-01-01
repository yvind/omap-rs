use super::{CombinedLineSymbol, SymbolSet, combined_symbol::smallest_nonzero};

impl CombinedLineSymbol {
    /// The smallest nonzero minimum length (in paper mm) of the line symbols
    /// this symbol is made of. `0` if none has one.
    ///
    /// Takes the [`SymbolSet`] that owns the public components. A component no
    /// longer in the set contributes nothing.
    pub fn minimum_length(&self, symbol_set: &SymbolSet) -> f64 {
        let public = self.public_components().filter_map(|id| symbol_set.get(id));
        let lines = public.chain(self.private_components());
        smallest_nonzero(lines.map(|line| line.minimum_length.get()))
    }
}
