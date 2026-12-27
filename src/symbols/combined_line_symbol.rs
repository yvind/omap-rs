use super::{CombinedLineSymbol, SymbolSet, combined_symbol::smallest_nonzero};
use crate::symbols::Symbol;

impl CombinedLineSymbol {
    /// The smallest nonzero minimum length (in paper mm) of the line symbols
    /// this symbol reaches, at any depth. `0` if none has one.
    ///
    /// Takes the [`SymbolSet`] that owns the public components. A component no
    /// longer in the set contributes nothing.
    pub fn minimum_length(&self, symbol_set: &SymbolSet) -> f64 {
        let reached = symbol_set
            .symbols_reached_by(self)
            .map(|(_, symbol)| match symbol {
                Symbol::Line(line) => line.minimum_length.get(),
                Symbol::CombinedLine(combined) => combined.own_minimum_length(),
                _ => 0.,
            });
        smallest_nonzero(std::iter::once(self.own_minimum_length()).chain(reached))
    }

    /// The smallest nonzero minimum length of the private components.
    fn own_minimum_length(&self) -> f64 {
        smallest_nonzero(
            self.private_components()
                .map(|line| line.minimum_length.get()),
        )
    }
}
