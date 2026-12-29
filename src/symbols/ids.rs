use super::{
    AreaSymbol, CombinedAreaSymbol, CombinedLineSymbol, LineSymbol, PointSymbol, RectangleSymbol,
    Symbol, TextSymbol,
};
use crate::collection::{handles, kinds, resolves_to};

/// The kind of a symbol.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SymbolKind {
    /// A [`crate::symbols::LineSymbol`].
    Line,
    /// An [`crate::symbols::AreaSymbol`].
    Area,
    /// A [`crate::symbols::PointSymbol`].
    Point,
    /// A [`crate::symbols::TextSymbol`].
    Text,
    /// A [`crate::symbols::RectangleSymbol`].
    Rectangle,
    /// A [`crate::symbols::CombinedAreaSymbol`].
    CombinedArea,
    /// A [`crate::symbols::CombinedLineSymbol`].
    CombinedLine,
}

handles! {
    /// A handle to a symbol of any kind.
    SymbolId => [];

    /// A handle to the symbol used to render a path object: a line, an area, or
    /// either combined form.
    PathSymbolId => [SymbolId];

    /// A handle to the symbol used to render a line object: a
    /// [`crate::symbols::LineSymbol`] or a
    /// [`crate::symbols::CombinedLineSymbol`].
    LinePathSymbolId => [PathSymbolId, SymbolId];

    /// A handle to the symbol used to render an area object: an
    /// [`crate::symbols::AreaSymbol`] or a
    /// [`crate::symbols::CombinedAreaSymbol`].
    AreaPathSymbolId => [PathSymbolId, SymbolId];

    /// A handle to a [`crate::symbols::PointSymbol`].
    PointSymbolId => [SymbolId];

    /// A handle to a [`crate::symbols::TextSymbol`].
    TextSymbolId => [SymbolId];

    /// A handle to a [`crate::symbols::RectangleSymbol`].
    RectangleSymbolId => [SymbolId];

    /// A handle to a [`crate::symbols::LineSymbol`].
    LineSymbolId => [LinePathSymbolId, PathSymbolId, SymbolId];

    /// A handle to a [`crate::symbols::CombinedLineSymbol`].
    CombinedLineSymbolId => [LinePathSymbolId, PathSymbolId, SymbolId];

    /// A handle to an [`crate::symbols::AreaSymbol`].
    AreaSymbolId => [AreaPathSymbolId, PathSymbolId, SymbolId];

    /// A handle to a [`crate::symbols::CombinedAreaSymbol`].
    CombinedAreaSymbolId => [AreaPathSymbolId, PathSymbolId, SymbolId];
}

resolves_to! {
    SymbolId: Symbol => Symbol, symbol => symbol;
    PathSymbolId: Symbol => Symbol,
        symbol @ (Symbol::Line(_) | Symbol::Area(_) | Symbol::CombinedLine(_) | Symbol::CombinedArea(_)) => symbol;
    LinePathSymbolId: Symbol => Symbol,
        symbol @ (Symbol::Line(_) | Symbol::CombinedLine(_)) => symbol;
    AreaPathSymbolId: Symbol => Symbol,
        symbol @ (Symbol::Area(_) | Symbol::CombinedArea(_)) => symbol;
    PointSymbolId: Symbol => PointSymbol, Symbol::Point(symbol) => symbol;
    TextSymbolId: Symbol => TextSymbol, Symbol::Text(symbol) => symbol;
    RectangleSymbolId: Symbol => RectangleSymbol, Symbol::Rectangle(symbol) => symbol;
    LineSymbolId: Symbol => LineSymbol, Symbol::Line(symbol) => symbol;
    AreaSymbolId: Symbol => AreaSymbol, Symbol::Area(symbol) => symbol;
    CombinedLineSymbolId: Symbol => CombinedLineSymbol, Symbol::CombinedLine(symbol) => symbol;
    CombinedAreaSymbolId: Symbol => CombinedAreaSymbol, Symbol::CombinedArea(symbol) => symbol;
}

kinds! {
    Symbol => SymbolId;
    PointSymbol => PointSymbolId;
    TextSymbol => TextSymbolId;
    RectangleSymbol => RectangleSymbolId;
    LineSymbol => LineSymbolId;
    AreaSymbol => AreaSymbolId;
    CombinedLineSymbol => CombinedLineSymbolId;
    CombinedAreaSymbol => CombinedAreaSymbolId;
}
