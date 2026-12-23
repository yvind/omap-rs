//! Copying symbols and objects from one map to another.

#![cfg(feature = "xml")]

use std::num::NonZeroU32;

use geo_types::{LineString, Point};
use omap::colors::{Cmyk, Color, ColorComponent, ColorId, MixedColor, SpotColor, SymbolColor};
use omap::objects::{LineObject, PointObject};
use omap::symbols::{CombinedLineSymbol, Component, LineSymbol, PointSymbol, Symbol, SymbolId};
use omap::{Code, Omap, Standard, UnitF64};

fn empty() -> Omap {
    Omap::new(NonZeroU32::new(15_000).expect("nonzero"))
}

fn spot(name: &str) -> SpotColor {
    SpotColor::new(name, name, Cmyk::default())
}

fn color_names(map: &Omap) -> Vec<&str> {
    map.color_set.values().map(|color| color.name()).collect()
}

fn line(name: &str, color: impl Into<ColorId>) -> LineSymbol {
    LineSymbol::new(Code::new(1, 0, 0), name).with_color(SymbolColor::Color(color.into()))
}

#[test]
fn every_symbol_of_a_standard_imports_into_an_empty_map() {
    let isom = Omap::from_standard(Standard::Isom15000);
    let mut map = empty();

    for symbol in &isom.symbol_set {
        let here = map.import_symbols(&isom, [symbol.id()])[0].expect("it is in isom");
        let copy = map.symbol_set.get(here).expect("was imported");
        assert_eq!(copy.name(), symbol.name());
        let colors = |map: &Omap, symbol: &Symbol| -> Vec<String> {
            symbol
                .colors(&map.symbol_set)
                .into_iter()
                .map(|id| map.color_set.get(id).expect("resolves").name().to_owned())
                .collect()
        };
        assert_eq!(colors(&map, copy), colors(&isom, &symbol));
    }

    assert_eq!(map.symbol_set.len(), isom.symbol_set.len());
    map.validate().expect("nothing refers to the other map");
    let order: Vec<_> = color_names(&isom)
        .into_iter()
        .filter(|name| color_names(&map).contains(name))
        .collect();
    assert_eq!(color_names(&map), order, "the colors keep their order");
    omap::xml::write(&map, &mut Vec::new()).expect("writes");
}

#[test]
fn what_the_map_already_has_is_not_added_again() {
    let isom = Omap::from_standard(Standard::Isom15000);
    let mut map = Omap::from_standard(Standard::Isom15000);
    let first = map.symbol_set.at(0).expect("ISOM has symbols").id();
    map.symbol_set
        .get_mut(first)
        .expect("was found")
        .common_mut()
        .is_hidden = true;

    let ids = isom.symbol_set.iter().map(|symbol| symbol.id());
    let here = map.import_symbols(&isom, ids);
    assert!(here.iter().all(Option::is_some));

    assert_eq!(map.symbol_set.len(), isom.symbol_set.len());
    assert_eq!(map.color_set.len(), isom.color_set.len());
    assert!(
        map.symbol_set
            .get(first)
            .expect("still here")
            .common()
            .is_hidden
    );
}

#[test]
fn a_new_color_goes_above_the_colors_below_it_in_the_other_map() {
    let mut from = empty();
    let _top = from.color_set.add(spot("top"));
    let new = from.color_set.add(spot("new"));
    let _bottom = from.color_set.add(spot("bottom"));
    let mixed = from.color_set.insert(
        1,
        MixedColor::new(
            "mixed",
            vec![ColorComponent {
                factor: UnitF64::one(),
                color: new,
            }],
        ),
    );
    let symbol = from.symbol_set.add(line("line", mixed.expect("in range")));
    let mut map = empty();
    for name in ["top", "own", "bottom"] {
        let _id = map.color_set.add(spot(name));
    }

    let symbol = map.import_symbols(&from, [symbol])[0].expect("it is there");

    assert_eq!(color_names(&map), ["top", "own", "mixed", "new", "bottom"]);
    let colors: Vec<_> = map.symbol_set.get(symbol).expect("was imported").colors();
    assert_eq!(colors, [map.color_set.at(2).expect("mixed").id()]);
    map.validate()
        .expect("the mixed color uses this map's spot");
}

/// The spot color is new, and the mixed color below it is not.
#[test]
fn a_new_spot_color_goes_above_a_mixed_color_the_map_has() {
    let grey = |black| {
        MixedColor::new(
            "grey",
            vec![ColorComponent {
                factor: UnitF64::one(),
                color: black,
            }],
        )
    };
    let mut from = empty();
    let new = from.color_set.add(spot("new"));
    let black = from.color_set.add(spot("black"));
    let _grey = from.color_set.insert(1, grey(black)).expect("in range");
    let symbol = from.symbol_set.add(line("line", new));
    let mut map = empty();
    let _top = map.color_set.add(spot("top"));
    let black = map.color_set.add(spot("black"));
    let _grey = map.color_set.insert(1, grey(black)).expect("in range");

    let _here = map.import_symbols(&from, [symbol])[0].expect("it is there");

    assert_eq!(color_names(&map), ["top", "new", "grey", "black"]);
}

/// Two colors, or two symbols, that are equal but not the same.
#[test]
fn equal_colors_and_symbols_are_not_mixed_up() {
    let mut from = empty();
    let _first = from.color_set.add(spot("twin"));
    let second = from.color_set.add(spot("twin"));
    let _first = from.symbol_set.add(line("line", second));
    let symbol = from.symbol_set.add(line("line", second));

    let mut same = from.clone();
    assert_eq!(same.import_symbols(&from, [symbol])[0], Some(symbol));
    assert_eq!((same.color_set.len(), same.symbol_set.len()), (2, 2));

    let mut map = empty();
    let here = map.import_symbols(&from, [symbol])[0];
    assert_eq!(map.import_symbols(&from, [symbol])[0], here);
    assert_eq!((map.color_set.len(), map.symbol_set.len()), (1, 1));
}

#[test]
fn objects_come_with_their_symbols() {
    let mut from = Omap::from_standard(Standard::Isom15000);
    let mut combined = CombinedLineSymbol::new(Code::new(2, 0, 0), "combined");
    let black = from
        .color_set
        .iter_of::<SpotColor>()
        .next()
        .expect("ISOM has a spot color")
        .id();
    let part = from.symbol_set.add(line("part", black));
    combined
        .components
        .push(Component::Public(Some(part.into())));
    let combined = from.symbol_set.add(combined);
    let path = LineString::from(vec![(0., 0.), (1., 1.)]);
    let removed = from.add_object(PointObject::new(None, Point::new(0., 0.)));
    let ids = [
        from.add_object(LineObject::new(Some(combined.into()), path.clone())),
        removed,
        from.add_object(PointObject::new(None, Point::new(3., 4.))),
        from.add_object(LineObject::new(Some(combined.into()), path)),
    ];
    let _object = from.objects.remove(removed);
    let mut map = empty();

    let here = map.import_objects(&from, ids);

    assert_eq!(here.len(), 3, "the removed object is skipped");
    let symbols: Vec<Option<SymbolId>> = here
        .iter()
        .map(|&id| map.objects.get(id).expect("was imported").symbol())
        .collect();
    assert!(symbols[0].is_some());
    assert_eq!(symbols, [symbols[0], None, symbols[0]]);
    let names: Vec<_> = map.symbol_set.values().map(Symbol::name).collect();
    assert_eq!(names, ["part", "combined"], "a component comes first");
    assert_eq!(color_names(&map).len(), 1);
    map.validate().expect("nothing refers to the other map");
}

#[test]
fn a_symbol_of_the_other_map_that_is_gone_is_not_imported() {
    let mut from = empty();
    let gone = from
        .symbol_set
        .add(PointSymbol::new(Code::default(), "gone"));
    let _removed = from.symbol_set.remove(gone);

    let mut map = empty();

    assert_eq!(map.import_symbols(&from, [gone])[0], None);
    assert!(map.symbol_set.is_empty());
}

#[test]
fn importing_a_symbol_that_contains_itself_ends() {
    let mut from = empty();
    let combined = from
        .symbol_set
        .add(CombinedLineSymbol::new(Code::default(), "loop"));
    from.symbol_set
        .get_mut(combined)
        .expect("was added")
        .components
        .push(Component::Public(Some(combined.into())));
    let mut map = empty();

    let _here = map.import_symbols(&from, [combined])[0].expect("it is there");

    map.validate().expect("the component was dropped");
}

/// Each symbol is a part of the one before it, so all of them are begun before
/// the first is done.
#[test]
fn a_long_chain_of_symbols_is_imported() {
    const LENGTH: usize = 5_000;
    let mut from = empty();
    let mut last = from
        .symbol_set
        .add(CombinedLineSymbol::new(Code::default(), "0"));
    for i in 1..LENGTH {
        let next = CombinedLineSymbol::new(Code::default(), i.to_string());
        let next = next.with_component(Component::Public(Some(last.into())));
        last = from.symbol_set.add(next);
    }
    let len = from.symbol_set.len();
    for i in 0..len / 2 {
        from.symbol_set.swap(i, len - 1 - i).expect("in range");
    }

    // With little stack, to not need a longer chain.
    let import = move || {
        let mut map = empty();
        assert!(map.import_symbols(&from, [last])[0].is_some());
        assert_eq!(map.symbol_set.len(), LENGTH);
    };
    let thread = std::thread::Builder::new().stack_size(256 * 1024);
    let thread = thread.spawn(import).expect("starts");
    thread.join().expect("imports");
}

#[test]
fn a_symbol_or_color_of_any_kind_can_be_added() {
    let mut map = empty();
    let symbol = Symbol::from(PointSymbol::new(Code::default(), "point"));

    let id: SymbolId = map.symbol_set.add(symbol.clone());

    assert_eq!(map.symbol_set.get(id), Some(&symbol));
    let color = Color::from(spot("any"));
    let id: ColorId = map.color_set.add(color.clone());
    assert_eq!(map.color_set.get(id), Some(&color));
}
