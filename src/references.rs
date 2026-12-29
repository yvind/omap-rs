//! The references a map value holds to colors and symbols.
//!
//! Every value that can name a color or a symbol says which ones through
//! [`References::references`], and points them elsewhere or drops them through
//! [`References::rewrite`]. Everything else is derived from those two:
//! [`References::dangles`], [`References::prune`], [`crate::Omap::validate`],
//! [`crate::Omap::prune_dangling_references`], importing from another map and
//! the `colors()` methods of the symbols.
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
//!
//! A reference that does not resolve is either to a removed value, or one that
//! changed to a kind the handle cannot name, which is valid and written as
//! none, or foreign: issued by another map's set, which is a mistake
//! [`crate::Omap::validate`] reports. Pruning drops both.

use crate::collection::sealed::RawHandle;
use crate::colors::{Color, ColorId, ColorSet, MixedColor, SymbolColor};
use crate::objects::{AreaObject, LineObject, MapObject, PointObject, RectangleObject, TextObject};
use crate::symbols::{
    AreaOrLineSymbol, AreaPathSymbolId, AreaSymbol, BorderStyle, CombinedSymbol, Component,
    DashSymbol, Element, FillPattern, Framing, LineBelow, LinePathSymbolId, LineSymbol,
    LineSymbolBorder, MidSymbol, PatternKind, PointSymbol, PointSymbolId, RectangleSymbol,
    RectangleSymbolId, Symbol, SymbolId, SymbolSet, TextSymbol, TextSymbolId,
};

/// A color or symbol a value refers to, and whether the handle there can name
/// one of its kind.
#[derive(Debug, Clone, Copy)]
pub enum Reference {
    Color(ColorId, fn(&Color) -> bool),
    Symbol(SymbolId, fn(&Symbol) -> bool),
}

impl Reference {
    fn color<I: RawHandle<Item = Color>>(id: I) -> Self {
        Self::Color(ColorId::from_key(id.key()), |color| {
            I::narrow(color).is_some()
        })
    }

    fn symbol<I: RawHandle<Item = Symbol>>(id: I) -> Self {
        Self::Symbol(SymbolId::from_key(id.key()), |symbol| {
            I::narrow(symbol).is_some()
        })
    }
}

/// The handles still present in each set.
///
/// A snapshot, so the sets can be changed while it is consulted.
pub struct Live {
    symbols: SymbolSet,
    colors: ColorSet,
}

impl Live {
    /// A snapshot of the two sets. This is cheap, as the sets are shared.
    pub(crate) fn of(color_set: &ColorSet, symbol_set: &SymbolSet) -> Self {
        Self {
            symbols: symbol_set.clone(),
            colors: color_set.clone(),
        }
    }

    pub(crate) fn holds(&self, reference: Reference) -> bool {
        match reference {
            Reference::Color(id, can_name) => self.colors.get(id).is_some_and(can_name),
            Reference::Symbol(id, can_name) => self.symbols.get(id).is_some_and(can_name),
        }
    }

    /// Whether the set `reference` points into issued it. If not, it is from
    /// another map.
    fn issued(&self, reference: Reference) -> bool {
        match reference {
            Reference::Color(id, _) => self.colors.issued(id),
            Reference::Symbol(id, _) => self.symbols.issued(id),
        }
    }
}

/// What each reference becomes in [`References::rewrite`]. `None` drops it.
pub trait Rewrite {
    fn color<I: RawHandle<Item = Color>>(&self, id: I) -> Option<I>;
    fn symbol<I: RawHandle<Item = Symbol>>(&self, id: I) -> Option<I>;
}

/// Keeps the references that resolve.
impl Rewrite for Live {
    fn color<I: RawHandle<Item = Color>>(&self, id: I) -> Option<I> {
        self.colors.contains(id).then_some(id)
    }

    fn symbol<I: RawHandle<Item = Symbol>>(&self, id: I) -> Option<I> {
        self.symbols.contains(id).then_some(id)
    }
}

/// The colors and symbols a value refers to.
pub trait References {
    /// Call `visit` with every color and symbol this value refers to.
    fn references(&self, visit: &mut impl FnMut(Reference));

    /// Replace every reference with what `to` makes of it, or drop it.
    ///
    /// Must reach exactly the references [`References::references`] visits:
    /// after a prune, the value no longer [dangles](References::dangles).
    fn rewrite(&mut self, to: &impl Rewrite);

    /// Drop every reference `live` does not hold.
    fn prune(&mut self, live: &Live) {
        self.rewrite(live);
    }

    /// The first reference that is `wanted`.
    fn find(&self, wanted: impl Fn(Reference) -> bool) -> Option<Reference> {
        let mut found = None;
        self.references(&mut |reference| {
            if found.is_none() && wanted(reference) {
                found = Some(reference);
            }
        });
        found
    }

    /// Whether [`References::prune`] would change anything.
    fn dangles(&self, live: &Live) -> bool {
        self.find(|reference| !live.holds(reference)).is_some()
    }

    /// The first reference into another map's set. One to a removed value is
    /// not.
    fn first_foreign(&self, live: &Live) -> Option<Reference> {
        self.find(|reference| !live.issued(reference))
    }
}

/// Every color `value` refers to itself, in walk order.
pub(crate) fn own_colors(value: &impl References) -> Vec<ColorId> {
    let mut colors = Vec::new();
    value.references(&mut |reference| {
        if let Reference::Color(id, _) = reference {
            colors.push(id);
        }
    });
    colors
}

/// Every symbol in `symbol_set` that `value` refers to itself, in walk order. Not
/// one that changed to a kind that the handle in `value` cannot name.
pub(crate) fn own_symbols(value: &impl References, symbol_set: &SymbolSet) -> Vec<SymbolId> {
    let mut symbols = Vec::new();
    value.references(&mut |reference| {
        if let Reference::Symbol(id, can_name) = reference
            && symbol_set.get(id).is_some_and(can_name)
        {
            symbols.push(id);
        }
    });
    symbols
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
            visit(Reference::color(id));
        }
    }

    fn rewrite(&mut self, to: &impl Rewrite) {
        if let Self::Color(id) = *self {
            *self = to.color(id).map_or(Self::NoColor, Self::Color);
        }
    }
}

impl<T: References> References for Option<T> {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        if let Some(value) = self {
            value.references(visit);
        }
    }

    fn rewrite(&mut self, to: &impl Rewrite) {
        if let Some(value) = self {
            value.rewrite(to);
        }
    }
}

impl<T: References> References for Vec<T> {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        for value in self {
            value.references(visit);
        }
    }

    fn rewrite(&mut self, to: &impl Rewrite) {
        for value in self {
            value.rewrite(to);
        }
    }
}

impl<T: References> References for Box<T> {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        (**self).references(visit);
    }

    fn rewrite(&mut self, to: &impl Rewrite) {
        (**self).rewrite(to);
    }
}

impl References for Color {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        match self {
            Self::Spot(_) => (),
            Self::Mixed(color) => color.references(visit),
        }
    }

    fn rewrite(&mut self, to: &impl Rewrite) {
        match self {
            Self::Spot(_) => (),
            Self::Mixed(color) => color.rewrite(to),
        }
    }
}

/// A share of a removed spot color means nothing, so it is removed, as
/// Mapper does. A mixed color can be left with no components.
impl References for MixedColor {
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        for component in &self.components {
            visit(Reference::color(component.color));
        }
    }

    fn rewrite(&mut self, to: &impl Rewrite) {
        self.components.retain_mut(|component| {
            let color = to.color(component.color);
            component.color = color.unwrap_or(component.color);
            color.is_some()
        });
    }
}

/// Implements [`References`] for structs by the fields that hold references.
macro_rules! references_of_fields {
    ($($type:ty { $($field:ident),+ })+) => {$(
        impl References for $type {
            fn references(&self, visit: &mut impl FnMut(Reference)) {
                $(self.$field.references(visit);)+
            }

            fn rewrite(&mut self, to: &impl Rewrite) {
                $(self.$field.rewrite(to);)+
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

            fn rewrite(&mut self, to: &impl Rewrite) {
                match self {
                    $(Self::$variant $fields => { $($held.rewrite(to);)+ })+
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
                    visit(Reference::symbol(*id));
                }
            }

            fn rewrite(&mut self, to: &impl Rewrite) {
                *self = self.and_then(|id| to.symbol(id));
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
impl<Id: RawHandle<Item = Symbol> + Into<SymbolId>, S: References> References
    for CombinedSymbol<Id, S>
{
    fn references(&self, visit: &mut impl FnMut(Reference)) {
        for component in &self.components {
            match component {
                Component::Public(Some(id)) => visit(Reference::symbol(*id)),
                Component::Public(None) => (),
                Component::Private(symbol) => symbol.references(visit),
            }
        }
    }

    fn rewrite(&mut self, to: &impl Rewrite) {
        for component in &mut self.components {
            match component {
                Component::Public(id) => {
                    *id = id.and_then(|id| to.symbol(id));
                }
                Component::Private(symbol) => symbol.rewrite(to),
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
            ["kept", "gone"].map(|name| colors.add(SpotColor::new(name, name, cmyk)));
        let _removed = colors.remove(gone);
        let mut symbols = SymbolSet::new("test");
        let [line, gone_line] =
            ["kept", "gone"].map(|name| symbols.add(LineSymbol::new(Code::default(), name)));
        let _removed = symbols.remove(gone_line);
        let live = Live::of(&colors, &symbols);

        let share = |color: SpotColorId| ColorComponent {
            factor: UnitF64::one(),
            color,
        };
        let mut mixed = MixedColor::new("mixed", vec![share(gone), share(kept)]);
        assert!(mixed.dangles(&live));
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
        let color = |id: SpotColorId| SymbolColor::Color(id.into());
        let mut symbol = combined(
            [Some(gone_line.into()), Some(line.into())],
            [color(gone), color(kept)],
        );
        symbol.prune(&live);
        assert!(!symbol.dangles(&live));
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
        let mut color = |name: &str| ColorId::from(colors.add(SpotColor::new(name, name, cmyk)));
        let (own, inner, public) = (color("own"), color("inner"), color("public"));
        let last = color("last");

        let mut symbol_set = SymbolSet::new("test");
        let area = symbol_set
            .add(AreaSymbol::new(Code::default(), "public").with_color(SymbolColor::Color(public)));
        let last_area = symbol_set
            .add(AreaSymbol::new(Code::default(), "last").with_color(SymbolColor::Color(last)));
        let mut private_line = LineSymbol::new(Code::default(), "private");
        private_line.color = SymbolColor::Color(inner);
        let mut inner_combined = CombinedAreaSymbol::new(Code::default(), "inner");
        inner_combined
            .components
            .push(Component::Private(AreaOrLineSymbol::Line(private_line)));
        inner_combined
            .components
            .push(Component::Public(Some(area.into())));
        let inner_combined = symbol_set.add(inner_combined);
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
