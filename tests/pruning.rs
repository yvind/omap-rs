//! For every color and symbol in the bundled maps: removing it leaves the map
//! valid, pruning then changes the map only if something used it, and pruning
//! again changes nothing.

#![cfg(feature = "xml")]

use omap::{
    Omap,
    colors::{Color, ColorId},
    symbols::{Symbol, SymbolId},
};

const MAPS: [(&str, &[u8]); 4] = [
    (
        "isom_15000",
        include_bytes!("../src/default_maps/isom_15000.omap"),
    ),
    (
        "isom_10000",
        include_bytes!("../src/default_maps/isom_10000.omap"),
    ),
    (
        "issprom_4000",
        include_bytes!("../src/default_maps/issprom_4000.omap"),
    ),
    (
        "from_path",
        include_bytes!("../example_data/from_path.omap"),
    ),
];

fn maps() -> impl Iterator<Item = (&'static str, Omap)> {
    MAPS.into_iter().map(|(name, bytes)| {
        let map = omap::xml::read(bytes).expect("map parses").map;
        map.validate()
            .expect("a map as read has no dangling reference");
        (name, map)
    })
}

/// Whether a mixed color or a symbol in `map` uses `color`.
fn uses_color(map: &Omap, color: ColorId) -> bool {
    let mixed = map.color_set.values().any(|value| match value {
        Color::Mixed(mixed) => mixed
            .components
            .iter()
            .any(|component| ColorId::from(component.color) == color),
        Color::Spot(_) => false,
    });
    mixed
        || map
            .symbol_set
            .values()
            .any(|symbol| symbol.colors(&map.symbol_set).contains(&color))
}

/// Whether an object or a combined symbol in `map` uses `symbol`.
fn uses_symbol(map: &Omap, symbol: SymbolId) -> bool {
    let component = map.symbol_set.values().any(|value| match value {
        Symbol::CombinedArea(c) => c.public_components().any(|id| SymbolId::from(id) == symbol),
        Symbol::CombinedLine(c) => c.public_components().any(|id| SymbolId::from(id) == symbol),
        _ => false,
    });
    component
        || map
            .objects
            .values()
            .any(|object| object.symbol() == Some(symbol))
}

/// Whether `a` and `b` share every color, symbol, part and object.
fn shares_everything(a: &Omap, b: &Omap) -> bool {
    let colors = a.color_set.iter().map(|entry| entry.id()).all(|id| {
        std::ptr::eq(
            a.color_set.get(id).expect("resolves"),
            b.color_set.get(id).expect("resolves"),
        )
    });
    let symbols = a.symbol_set.iter().map(|symbol| symbol.id()).all(|id| {
        std::ptr::eq(
            a.symbol_set.get(id).expect("resolves"),
            b.symbol_set.get(id).expect("resolves"),
        )
    });
    let parts = a.parts.iter().map(|entry| entry.id()).all(|id| {
        std::ptr::eq(
            a.parts.get(id).expect("resolves"),
            b.parts.get(id).expect("resolves"),
        )
    });
    let objects = a.objects.iter().map(|entry| entry.id()).all(|id| {
        std::ptr::eq(
            a.objects.get(id).expect("resolves"),
            b.objects.get(id).expect("resolves"),
        )
    });
    colors && symbols && parts && objects
}

/// After `remove` takes one value out of a copy of `map`: the map is valid, a
/// prune copies something exactly when `used`, and pruning again copies
/// nothing.
fn assert_agree(name: &str, map: &Omap, used: bool, remove: impl FnOnce(&mut Omap)) {
    let mut map = map.clone();
    remove(&mut map);
    map.validate()
        .unwrap_or_else(|error| panic!("{name}: a removed value is valid: {error}"));

    let removed = map.clone();
    map.prune_dangling_references();
    assert_eq!(!shares_everything(&map, &removed), used, "{name}: prune");
    map.validate()
        .unwrap_or_else(|error| panic!("{name}: invalid after a prune: {error}"));

    let pruned = map.clone();
    map.prune_dangling_references();
    assert!(
        shares_everything(&map, &pruned),
        "{name}: a second prune copied something"
    );
}

#[test]
fn pruning_after_removing_a_color_changes_only_its_users() {
    for (name, map) in maps() {
        for color in map.color_set.iter().map(|entry| entry.id()) {
            let used = uses_color(&map, color);
            assert_agree(name, &map, used, |map| {
                let _removed = map.color_set.remove(color);
            });
        }
    }
}

#[test]
fn pruning_after_removing_a_symbol_changes_only_its_users() {
    for (name, map) in maps() {
        for symbol in map.symbol_set.iter().map(|symbol| symbol.id()) {
            let used = uses_symbol(&map, symbol);
            assert_agree(name, &map, used, |map| {
                let _removed = map.symbol_set.remove(symbol);
            });
        }
    }
}
