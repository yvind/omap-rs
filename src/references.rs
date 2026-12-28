//! The references a map value holds to colors and symbols.
//!
//! Every value that can name a color or a symbol says which ones through
//! [`References::references`], and drops the ones that no longer resolve
//! through [`References::prune`]. Everything else is derived from those two:
//! [`References::dangling`], [`crate::Omap::prune_dangling_references`] and the
//! `colors()` methods of the symbols, which [`crate::Omap::validate`] checks.
//!
//! A value's references are its own fields and those of any symbol embedded in
//! it (a line's start symbol, a point's elements, a combined symbol's private
//! components). A public combined-symbol component is one symbol reference:
//! the colors of that symbol are its own, not the combined symbol's.
//!
//! Pruning does what Mapper does when a color or symbol is deleted:
//! a dangling color becomes [`SymbolColor::NoColor`], a dangling symbol becomes
//! `None`, and a dangling mixed-color component is removed.
//! A reference that still resolves is left exactly as it is.

use std::collections::HashSet;

use crate::colors::{Color, ColorId, ColorKey, ColorSet, MixedColor, SymbolColor};
use crate::objects::{AreaObject, LineObject, MapObject, PointObject, RectangleObject, TextObject};
use crate::symbols::{
    AreaOrLineSymbol, AreaPathSymbolId, AreaSymbol, BorderStyle, CombinedSymbol, Component,
    DashSymbol, Element, FillPattern, Framing, LineBelow, LinePathSymbolId, LineSymbol,
    LineSymbolBorder, MidSymbol, PatternKind, PointSymbol, PointSymbolId, RectangleSymbol,
    RectangleSymbolId, Symbol, SymbolId, SymbolKey, SymbolSet, TextSymbol, TextSymbolId,
};

/// A color or symbol a value refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reference {
    Color(ColorId),
    Symbol(SymbolId),
}

/// The handles still present in each set.
pub struct Live {
    symbols: HashSet<SymbolKey>,
    colors: HashSet<ColorKey>,
}

impl Live {
    /// The handles in the two sets now.
    pub(crate) fn of(color_set: &ColorSet, symbol_set: &SymbolSet) -> Self {
        Self {
            symbols: symbol_set.ids().map(|id| id.0).collect(),
            colors: color_set.ids().map(|id| id.0).collect(),
        }
    }

    pub(crate) fn holds(&self, reference: Reference) -> bool {
        match reference {
            Reference::Color(id) => self.colors.contains(&id.0),
            Reference::Symbol(id) => self.symbols.contains(&id.0),
        }
    }

    fn holds_color(&self, id: impl Into<ColorId>) -> bool {
        self.holds(Reference::Color(id.into()))
    }

    fn holds_symbol(&self, id: impl Into<SymbolId>) -> bool {
        self.holds(Reference::Symbol(id.into()))
    }
}

/// The colors and symbols a value refers to.
pub trait References {
    /// Call `visit` with every color and symbol this value refers to.
    fn references(&self, visit: &mut impl FnMut(Reference));

    /// Drop every reference `live` does not hold.
    ///
    /// Must reach exactly the references [`References::references`] visits:
    /// after a prune, [`References::dangling`] is `None`.
    fn prune(&mut self, live: &Live);

    /// The first reference `live` does not hold. If there is none,
    /// [`References::prune`] changes nothing.
    fn dangling(&self, live: &Live) -> Option<Reference> {
        let mut dangling = None;
        self.references(&mut |reference| {
            if dangling.is_none() && !live.holds(reference) {
                dangling = Some(reference);
            }
        });
        dangling
    }
}

/// Every color `value` refers to itself, in walk order.
pub(crate) fn own_colors(value: &impl References) -> Vec<ColorId> {
    let mut colors = Vec::new();
    value.references(&mut |reference| {
        if let Reference::Color(id) = reference {
            colors.push(id);
        }
    });
    colors
}

/// Every color `symbol` refers to, following public combined-symbol components
/// into `symbol_set`. A component no longer in the set contributes no colors.
pub(crate) fn colors_through(symbol: &impl References, symbol_set: &SymbolSet) -> Vec<ColorId> {
    let mut colors = own_colors(symbol);
    for (_, symbol) in symbol_set.symbols_reached_by(symbol) {
        colors.extend(own_colors(symbol));
    }
    colors
}

impl References for SymbolColor {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        if let Some(id) = self.id() {
            visit(Reference::Color(id));
        }
    }

    fn prune(&mut self, live: &Live) {
        if self.id().is_some_and(|id| !live.holds_color(id)) {
            *self = Self::NoColor;
        }
    }
}

impl<T: References> References for Option<T> {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        if let Some(value) = self {
            value.references(visit);
        }
    }

    fn prune(&mut self, live: &Live) {
        if let Some(value) = self {
            value.prune(live);
        }
    }
}

impl<T: References> References for Vec<T> {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        for value in self {
            value.references(visit);
        }
    }

    fn prune(&mut self, live: &Live) {
        for value in self {
            value.prune(live);
        }
    }
}

impl<T: References> References for Box<T> {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        (**self).references(visit);
    }

    fn prune(&mut self, live: &Live) {
        (**self).prune(live);
    }
}

impl References for Color {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        match self {
            Self::Spot(_) => (),
            Self::Mixed(color) => color.references(visit),
        }
    }

    fn prune(&mut self, live: &Live) {
        match self {
            Self::Spot(_) => (),
            Self::Mixed(color) => color.prune(live),
        }
    }
}

/// A share of a removed spot color means nothing, so it is removed, as
/// Mapper does. A mixed color can be left with no components.
impl References for MixedColor {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        for component in &self.components {
            visit(Reference::Color(component.color.into()));
        }
    }

    fn prune(&mut self, live: &Live) {
        self.components
            .retain(|component| live.holds_color(component.color));
    }
}

/// Implements [`References`] for structs by the fields that hold references.
macro_rules! references_of_fields {
    ($($type:ty { $($field:ident),+ })+) => {$(
        impl References for $type {
            fn references(&self, visit: &mut impl FnMut(Reference)) {
                $(self.$field.references(visit);)+
            }

            fn prune(&mut self, live: &Live) {
                $(self.$field.prune(live);)+
            }
        }
    )+};
}

references_of_fields! {
    PointSymbol { inner_color, outer_color, elements }
    LineSymbol {
        color, border, start_symbol, mid_symbol, end_symbol, dash_symbol
    }
    MidSymbol { symbol, second }
    DashSymbol { symbol }
    LineSymbolBorder { color }
    AreaSymbol { color, patterns }
    FillPattern { kind }
    TextSymbol { color, line_below, framing, framing_symbol }
    LineBelow { color }
    Framing { color }
    RectangleSymbol { color }
    PointObject { symbol }
    LineObject { symbol }
    AreaObject { symbol }
    TextObject { symbol }
    RectangleObject { symbol }
}

/// Implements [`References`] for enums by what each variant holds of them.
macro_rules! references_of_variants {
    ($($type:ty { $($variant:ident $fields:tt => $($held:ident),+;)+ })+) => {$(
        impl References for $type {
            fn references(&self, visit: &mut impl FnMut(Reference)) {
                match self {
                    $(Self::$variant $fields => { $($held.references(visit);)+ })+
                }
            }

            fn prune(&mut self, live: &Live) {
                match self {
                    $(Self::$variant $fields => { $($held.prune(live);)+ })+
                }
            }
        }
    )+};
}

references_of_variants! {
    Element {
        Point { symbol, .. } => symbol;
        Line { symbol, .. } => symbol;
        Area { symbol, .. } => symbol;
    }
    BorderStyle {
        SymmetricBorder { both } => both;
        AsymmetricBorder { left, right } => left, right;
    }
    PatternKind {
        Lines { color, .. } => color;
        Points { point, .. } => point;
    }
    AreaOrLineSymbol {
        Area(symbol) => symbol;
        Line(symbol) => symbol;
    }
    Symbol {
        Line(symbol) => symbol;
        Area(symbol) => symbol;
        Point(symbol) => symbol;
        Text(symbol) => symbol;
        Rectangle(symbol) => symbol;
        CombinedArea(symbol) => symbol;
        CombinedLine(symbol) => symbol;
    }
    MapObject {
        Point(object) => object;
        Line(object) => object;
        Area(object) => object;
        Text(object) => object;
        Rectangle(object) => object;
    }
}

/// Implements [`References`] for a handle that can be left out. One that is gone
/// becomes `None`.
macro_rules! references_of_ids {
    ($($id:ty),+) => {$(
        impl References for Option<$id> {
            fn references(&self, visit: &mut impl FnMut(Reference)) {
                if let Some(id) = self {
                    visit(Reference::Symbol((*id).into()));
                }
            }

            fn prune(&mut self, live: &Live) {
                let _gone = self.take_if(|id| !live.holds_symbol(*id));
            }
        }
    )+};
}

references_of_ids!(
    PointSymbolId,
    LinePathSymbolId,
    AreaPathSymbolId,
    TextSymbolId,
    RectangleSymbolId
);

/// A public component whose symbol is gone becomes `None` and keeps its place,
/// as in Mapper. A private one is walked like any embedded symbol.
impl<Id: Copy + Into<SymbolId>, S: References> References for CombinedSymbol<Id, S> {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        for component in &self.components {
            match component {
                Component::Public(Some(id)) => visit(Reference::Symbol((*id).into())),
                Component::Public(None) => (),
                Component::Private(symbol) => symbol.references(visit),
            }
        }
    }

    fn prune(&mut self, live: &Live) {
        for component in &mut self.components {
            match component {
                Component::Public(id) => {
                    let _gone = id.take_if(|id| !live.holds_symbol(*id));
                }
                Component::Private(symbol) => symbol.prune(live),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use geo_types::LineString;

    use super::{Live, References as _};
    use crate::{
        Code, UnitF64,
        colors::{
            Cmyk, ColorComponent, ColorId, ColorSet, MixedColor, SpotColor, SpotColorId,
            SymbolColor,
        },
        objects::LineObject,
        symbols::{
            AreaOrLineSymbol, AreaSymbol, CombinedAreaSymbol, Component, LineSymbol, SymbolSet,
        },
    };

    #[test]
    fn only_references_that_are_gone_are_pruned() {
        let mut colors = ColorSet::new();
        let cmyk = Cmyk::new(0., 0., 0., 1.).expect("Valid color");
        let [kept, gone] =
            ["kept", "gone"].map(|name| colors.push(SpotColor::new(name, name, cmyk)));
        let _removed = colors.remove(gone);
        let mut symbols = SymbolSet::new("test");
        let [line, gone_line] = ["kept", "gone"]
            .map(|name| symbols.add_line_symbol(LineSymbol::new(Code::default(), name)));
        let _removed = symbols.remove(gone_line.into());
        let live = Live::of(&colors, &symbols);

        let share = |color: ColorId| ColorComponent {
            factor: UnitF64::one(),
            color: SpotColorId(color.0),
        };
        let mut mixed = MixedColor::new("mixed", vec![share(gone), share(kept)]);
        assert!(mixed.dangling(&live).is_some());
        mixed.prune(&live);
        assert_eq!(mixed.components, [share(kept)]);

        let combined = |public: [_; 2], colors: [_; 2]| {
            let mut symbol = CombinedAreaSymbol::new(Code::default(), "combined");
            for id in public {
                symbol.components.push(Component::Public(id));
            }
            for color in colors {
                let area = AreaSymbol::new(Code::default(), "private").with_color(color);
                symbol
                    .components
                    .push(Component::Private(AreaOrLineSymbol::Area(area)));
            }
            symbol
        };
        let color = SymbolColor::Color;
        let mut symbol = combined(
            [Some(gone_line.into()), Some(line.into())],
            [color(gone), color(kept)],
        );
        symbol.prune(&live);
        assert!(symbol.dangling(&live).is_none());
        let expected = combined(
            [None, Some(line.into())],
            [SymbolColor::NoColor, color(kept)],
        );
        assert_eq!(symbol, expected);

        for (id, expected) in [(line, Some(line.into())), (gone_line, None)] {
            let path = LineString::from(vec![(0., 0.), (1., 1.)]);
            let mut object = LineObject::new(Some(id.into()), path);
            object.prune(&live);
            assert_eq!(object.symbol, expected);
        }
    }

    #[test]
    fn colors_include_private_parts_at_any_depth() {
        let mut colors = ColorSet::new();
        let cmyk = Cmyk::new(0., 0., 0., 1.).expect("Valid color");
        let mut color = |name: &str| colors.push(SpotColor::new(name, name, cmyk));
        let (own, inner, public) = (color("own"), color("inner"), color("public"));
        let last = color("last");

        let mut symbol_set = SymbolSet::new("test");
        let area = symbol_set.add_area_symbol(
            AreaSymbol::new(Code::default(), "public").with_color(SymbolColor::Color(public)),
        );
        let last_area = symbol_set.add_area_symbol(
            AreaSymbol::new(Code::default(), "last").with_color(SymbolColor::Color(last)),
        );
        let mut private_line = LineSymbol::new(Code::default(), "private");
        private_line.color = SymbolColor::Color(inner);
        let mut inner_combined = CombinedAreaSymbol::new(Code::default(), "inner");
        inner_combined
            .components
            .push(Component::Private(AreaOrLineSymbol::Line(private_line)));
        inner_combined
            .components
            .push(Component::Public(Some(area.into())));
        let inner_combined = symbol_set.add_combined_area_symbol(inner_combined);
        let mut outer = CombinedAreaSymbol::new(Code::default(), "outer");
        outer
            .components
            .push(Component::Private(AreaOrLineSymbol::Area(
                AreaSymbol::new(Code::default(), "private").with_color(SymbolColor::Color(own)),
            )));
        outer
            .components
            .push(Component::Public(Some(inner_combined.into())));
        outer
            .components
            .push(Component::Public(Some(last_area.into())));

        assert_eq!(
            outer.colors(&symbol_set),
            [own, inner, public, last],
            "own private, then the components in order"
        );
    }
}
