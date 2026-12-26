//! Combined symbols read back from a file.

#![cfg(feature = "xml")]

use std::fmt::Write as _;

use omap::geo_types::LineString;
use omap::objects::{LineObject, MapObject};
use omap::symbols::{
    AreaSymbol, CombinedAreaSymbol, CombinedLineSymbol, Component, LineSymbol, PointSymbol, Symbol,
    SymbolId, SymbolKind,
};
use omap::{Code, Omap, xml};

/// The file does not say which kind it is, so what it is made of decides.
#[test]
fn a_combined_symbol_is_a_line_only_if_it_is_made_of_lines() {
    use SymbolKind::{Area, CombinedArea, CombinedLine, Line};
    // The components of each combined symbol, by index. `None` was removed.
    let combined: [(&[Option<usize>], SymbolKind); 7] = [
        (&[Some(0)], CombinedLine),
        (&[Some(2)], CombinedLine),
        (&[Some(1)], CombinedArea),
        (&[Some(0), Some(4)], CombinedArea),
        (&[], CombinedArea),
        (&[None], CombinedArea),
        (&[Some(0), None], CombinedLine),
    ];
    let mut map = Omap::new(omap::Standard::Isom15000.scale_denominator());
    let symbols = &mut map.symbol_set;
    symbols.add(LineSymbol::new(Code::default(), "line"));
    symbols.add(AreaSymbol::new(Code::default(), "area"));
    for (components, _) in combined {
        let mut symbol = CombinedAreaSymbol::new(Code::default(), "combined");
        for component in components {
            let component = component.map(|index| {
                let component = symbols.at(index).expect("is there");
                component.narrow().expect("is a path symbol")
            });
            symbol.components.push(Component::Public(component));
        }
        symbols.add(symbol);
    }
    let mut bytes = Vec::new();
    xml::write(&map, &mut bytes).expect("writes");

    let read = xml::read(bytes.as_slice()).expect("reads");

    let kinds: Vec<_> = read.symbol_set.values().map(Symbol::kind).collect();
    let expected = combined.map(|(_, kind)| kind);
    assert_eq!(kinds, [&[Line, Area], expected.as_slice()].concat());
}

/// An empty component says nothing about what the others make.
#[test]
fn a_line_with_an_empty_component_reads_back_with_its_objects() {
    let mut map = Omap::new(omap::Standard::Isom15000.scale_denominator());
    let symbols = &mut map.symbol_set;
    let line = symbols.add(LineSymbol::new(Code::new(101, 0, 0), "line"));
    let empty = symbols.add(CombinedLineSymbol::new(Code::new(102, 0, 0), "empty"));
    let combined = symbols.add(
        CombinedLineSymbol::new(Code::new(103, 0, 0), "combined")
            .with_component(Component::Public(Some(empty.into())))
            .with_component(Component::Public(Some(line.into()))),
    );
    let path = LineString::from(vec![(0., 0.), (1., 0.)]);
    map.parts
        .get_mut(0)
        .expect("a map has a part")
        .add_object(LineObject::new(Some(combined.into()), path));
    let mut bytes = Vec::new();
    xml::write(&map, &mut bytes).expect("writes");

    let read = xml::read(bytes.as_slice()).expect("reads");

    let kinds: Vec<_> = read.symbol_set.values().map(Symbol::kind).collect();
    assert_eq!(
        kinds,
        [
            SymbolKind::Line,
            SymbolKind::CombinedLine,
            SymbolKind::CombinedLine
        ]
    );
    let object = read.iter_all_objects().next().expect("is kept");
    assert!(matches!(object, MapObject::Line(_)), "{object:?}");
}

/// Each symbol is a part of the next. Reading them takes no longer for each that
/// was read before.
#[test]
fn a_long_chain_of_combined_symbols_is_read() {
    const LENGTH: usize = 20_000;
    let mut map = Omap::new(omap::Standard::Isom15000.scale_denominator());
    map.symbol_set.add(LineSymbol::new(Code::default(), "line"));
    let mut file = Vec::new();
    xml::write(&map, &mut file).expect("writes");
    let file = String::from_utf8(file).expect("is UTF-8");
    let chain = |last_part: usize| {
        let mut symbols = String::new();
        // Backwards, so that no symbol comes after its part.
        for id in 1..=LENGTH {
            let part = if id == LENGTH { last_part } else { id + 1 };
            write!(
                symbols,
                r#"<symbol type="16" id="{id}"><combined_symbol parts="1"><part symbol="{part}"/></combined_symbol></symbol>"#
            )
            .expect("a string takes text");
        }
        xml::read(
            file.replace("</symbols>", &format!("{symbols}</symbols>"))
                .as_bytes(),
        )
    };

    let read = chain(0).expect("reads");
    let kinds = read.symbol_set.values().skip(1).map(Symbol::kind);
    assert_eq!(
        kinds
            .filter(|kind| *kind == SymbolKind::CombinedLine)
            .count(),
        LENGTH
    );
    assert!(matches!(
        chain(1),
        Err(xml::Error::Domain(omap::Error::Cycle))
    ));
    assert!(matches!(
        chain(LENGTH + 1),
        Err(xml::Error::UnknownSymbol(unknown)) if unknown == LENGTH + 1
    ));
}

/// A handle that cannot name the new kind stops resolving, and is written as
/// none rather than as a symbol the object cannot use.
#[test]
fn changing_a_symbol_to_another_kind_leaves_its_objects_without_one() {
    let mut map = Omap::new(omap::Standard::Isom15000.scale_denominator());
    let line = map.symbol_set.add(LineSymbol::new(Code::default(), "line"));
    map.parts
        .get_mut(0)
        .expect("a map has a part")
        .add_object(LineObject::new(
            Some(line.into()),
            LineString::from(vec![(0., 0.), (1., 1.)]),
        ));

    *map.symbol_set
        .get_mut(SymbolId::from(line))
        .expect("was added") = PointSymbol::new(Code::default(), "point").into();

    assert!(map.symbol_set.get(line).is_none());
    let mut bytes = Vec::new();
    xml::write(&map, &mut bytes).expect("writes");
    let read = xml::read(bytes.as_slice()).expect("reads back");
    assert_eq!(
        read.iter_all_objects()
            .next()
            .and_then(|object| object.symbol()),
        None
    );
}
