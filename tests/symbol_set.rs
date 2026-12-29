//! Combined symbols and their components in a symbol set.

use omap::symbols::{
    AreaOrLineSymbol, AreaSymbol, CombinedAreaSymbol, CombinedLineSymbol, CombinedLineSymbolId,
    Component, LinePathSymbolId, LineSymbol, SymbolId, SymbolSet,
};
use omap::{Code, NonNegativeF64};

fn mm(value: f64) -> NonNegativeF64 {
    NonNegativeF64::clamped_from(value)
}

#[test]
fn a_combined_symbol_contains_what_its_components_do() {
    let mut symbols = SymbolSet::new("test");
    let line = symbols.add(LineSymbol::new(Code::new(1, 0, 0), "line"));
    let other = symbols.add(LineSymbol::new(Code::new(2, 0, 0), "other"));
    let mut combined = |code, component: LinePathSymbolId| {
        symbols.add(
            CombinedLineSymbol::new(Code::new(code, 0, 0), "combined")
                .with_component(Component::Public(Some(component))),
        )
    };
    let inner = combined(3, line.into());
    let outer = combined(4, inner.into());
    let contains = |symbols: &SymbolSet, combined: CombinedLineSymbolId, other: SymbolId| {
        symbols
            .get(combined)
            .expect("is in the set")
            .contains_symbol(symbols, other)
    };
    assert!(contains(&symbols, outer, inner.into()));
    assert!(contains(&symbols, outer, line.into()));
    assert!(!contains(&symbols, outer, other.into()));
    assert!(!contains(&symbols, outer, outer.into()));

    let _removed = symbols.remove(line);
    assert!(contains(&symbols, inner, line.into()), "it is still named");
}

#[test]
fn the_smallest_minimum_of_any_component_counts() {
    let mut symbols = SymbolSet::new("test");
    let line = |minimum_length| {
        let mut line = LineSymbol::new(Code::default(), "line");
        line.minimum_length = mm(minimum_length);
        line
    };
    let area =
        |minimum_area| AreaSymbol::new(Code::default(), "area").with_minimum_area(mm(minimum_area));
    let none = symbols.add(line(0.));
    let long = symbols.add(line(3.));
    let lines = symbols.add(CombinedLineSymbol::new(Code::default(), "lines"));
    let length = |symbols: &SymbolSet| {
        let lines = symbols.get(lines).expect("is in the set");
        lines.minimum_length(symbols)
    };
    assert_eq!(length(&symbols), 0.);
    for (component, expected) in [
        (Component::Public(Some(none.into())), 0.),
        (Component::Public(Some(long.into())), 3.),
        (Component::Private(line(2.)), 2.),
        (Component::Private(line(4.)), 2.),
    ] {
        let symbol = symbols.get_mut(lines).expect("is in the set");
        symbol.components.push(component);
        assert_eq!(length(&symbols), expected);
    }

    let large = symbols.add(area(5.));
    let areas = symbols.add(CombinedAreaSymbol::new(Code::default(), "areas"));
    for (component, expected) in [
        (Component::Public(Some(lines.into())), 0.),
        (Component::Public(Some(large.into())), 5.),
        (Component::Private(AreaOrLineSymbol::Area(area(1.))), 1.),
    ] {
        let symbol = symbols.get_mut(areas).expect("is in the set");
        symbol.components.push(component);
        let areas = symbols.get(areas).expect("is in the set");
        assert_eq!(areas.minimum_area(&symbols), expected);
    }
}

/// As in Mapper: the places of the others stay the same.
#[test]
fn a_pruned_component_keeps_its_place() {
    let mut map = omap::Omap::new(std::num::NonZeroU32::new(10_000).expect("not zero"));
    let symbols = &mut map.symbol_set;
    let [first, gone, last] =
        [1, 2, 3].map(|code| symbols.add(LineSymbol::new(Code::new(code, 0, 0), "line")));
    let mut combined = CombinedLineSymbol::new(Code::default(), "combined");
    combined.components = [first, gone, last]
        .map(|line| Component::Public(Some(line.into())))
        .to_vec();
    let combined = symbols.add(combined);
    let _removed = symbols.remove(gone);

    map.prune_dangling_references();

    let combined = map.symbol_set.get(combined);
    let components = combined.expect("is kept").components.clone();
    assert_eq!(components.len(), 3);
    for (component, expected) in components.iter().zip([Some(first), None, Some(last)]) {
        let Component::Public(id) = component else {
            panic!("not public");
        };
        assert_eq!(id.map(SymbolId::from), expected.map(SymbolId::from));
    }
}

#[cfg(feature = "xml")]
#[test]
fn a_file_with_a_symbol_that_contains_itself_is_refused() {
    let mut map = omap::Omap::new(std::num::NonZeroU32::new(10_000).expect("not zero"));
    for name in ["a", "b"] {
        map.symbol_set.add(
            CombinedAreaSymbol::new(Code::default(), name).with_component(Component::Public(None)),
        );
    }
    let mut file = Vec::new();
    omap::xml::write(&map, &mut file).expect("writes");
    let file = String::from_utf8(file).expect("is UTF-8");
    assert!(omap::xml::read(file.as_bytes()).is_ok());

    // The first names the second, and the second the first.
    let cyclic = file
        .replacen(r#"symbol="-1""#, r#"symbol="1""#, 1)
        .replacen(r#"symbol="-1""#, r#"symbol="0""#, 1);
    assert!(matches!(
        omap::xml::read(cyclic.as_bytes()),
        Err(omap::xml::Error::Domain(omap::Error::Cycle))
    ));
}

#[test]
fn a_symbol_that_contains_itself_is_reported() {
    let mut map = omap::Omap::new(std::num::NonZeroU32::new(10_000).expect("not zero"));
    let symbols = &mut map.symbol_set;
    let combined = |name, component: Option<LinePathSymbolId>| {
        CombinedLineSymbol::new(Code::default(), name).with_component(Component::Public(component))
    };
    let _line = symbols.add(LineSymbol::new(Code::default(), "line"));
    let inner = symbols.add(combined("inner", None));
    let outer = symbols.add(combined("outer", Some(inner.into())));
    // Contains a cycle, but not itself.
    let _user = symbols.insert(0, combined("user", Some(outer.into())));
    assert_eq!(map.validate(), Ok(()));

    let inner = map.symbol_set.get_mut(inner).expect("is in the set");
    inner.components.push(Component::Public(Some(outer.into())));

    let cycle = omap::ValidationError::CombinedSymbolCycle { symbol_index: 2 };
    assert_eq!(map.validate(), Err(cycle));
}

/// A line cannot be made of an area, so what the area is made of is no concern of
/// the line's.
#[test]
fn a_component_that_became_an_area_makes_no_cycle() {
    let mut map = omap::Omap::new(std::num::NonZeroU32::new(10_000).expect("not zero"));
    let symbols = &mut map.symbol_set;
    let part = symbols.add(LineSymbol::new(Code::default(), "part"));
    let line = symbols.add(
        CombinedLineSymbol::new(Code::default(), "line")
            .with_component(Component::Public(Some(part.into()))),
    );
    let area = CombinedAreaSymbol::new(Code::default(), "area")
        .with_component(Component::Public(Some(line.into())));
    let part = symbols.get_mut(SymbolId::from(part));
    *part.expect("is in the set") = area.into();

    assert_eq!(map.validate(), Ok(()));
}
