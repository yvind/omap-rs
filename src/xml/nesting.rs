//! How many symbols can be in each other.
//!
//! Reading and writing use the stack for each symbol in a symbol. Without a limit, a
//! file could use all of it, and that ends the program. Both have the same limit, so
//! that every map we write can be read again.

use crate::symbols::{
    AreaOrLineSymbol, AreaSymbol, Element, LineSymbol, PatternKind, PointSymbol, Symbol,
};

/// The most symbols in each other, with the outer one. Real maps have a few.
pub(in crate::xml) const MAX_NESTED_SYMBOLS: usize = 25;

/// Whether `symbol` can be written. Public components are not counted, as they are
/// written on their own.
pub(in crate::xml) fn fits(symbol: &Symbol) -> bool {
    let left = MAX_NESTED_SYMBOLS;
    match symbol {
        Symbol::Point(point) => point_fits(point, left),
        Symbol::Line(line) => line_fits(line, left),
        Symbol::Area(area) => area_fits(area, left),
        Symbol::CombinedLine(combined) => combined
            .private_components()
            .all(|line| line_fits(line, left - 1)),
        Symbol::CombinedArea(combined) => combined.private_components().all(|part| match part {
            AreaOrLineSymbol::Line(line) => line_fits(line, left - 1),
            AreaOrLineSymbol::Area(area) => area_fits(area, left - 1),
        }),
        Symbol::Text(_) | Symbol::Rectangle(_) => true,
    }
}

/// Whether `point` and the symbols in it are at most `left` symbols in each other.
fn point_fits(point: &PointSymbol, left: usize) -> bool {
    left > 0
        && point.elements.iter().all(|element| match element {
            Element::Point { symbol, .. } => point_fits(symbol, left - 1),
            Element::Line { symbol, .. } => line_fits(symbol, left - 1),
            Element::Area { symbol, .. } => area_fits(symbol, left - 1),
        })
}

fn line_fits(line: &LineSymbol, left: usize) -> bool {
    let points = [
        line.start_symbol.as_deref(),
        line.mid_symbol.as_ref().map(|mid| &mid.symbol),
        line.end_symbol.as_deref(),
        line.dash_symbol.as_ref().map(|dash| &dash.symbol),
    ];
    left > 0
        && points
            .into_iter()
            .flatten()
            .all(|point| point_fits(point, left - 1))
}

fn area_fits(area: &AreaSymbol, left: usize) -> bool {
    left > 0
        && area.patterns.iter().all(|pattern| match &pattern.kind {
            PatternKind::Points { point, .. } => point_fits(point, left - 1),
            PatternKind::Lines { .. } => true,
        })
}
