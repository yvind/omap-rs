//! Combined symbols read back from a file.

#![cfg(feature = "xml")]

use omap::geo_types::LineString;
use omap::objects::{LineObject, MapObject};
use omap::symbols::{
    AreaSymbol, CombinedAreaSymbol, CombinedLineSymbol, Component, LineSymbol, Symbol, SymbolKind,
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
    symbols.add_line_symbol(LineSymbol::new(Code::default(), "line"));
    symbols.add_area_symbol(AreaSymbol::new(Code::default(), "area"));
    for (components, _) in combined {
        let id =
            symbols.add_combined_area_symbol(CombinedAreaSymbol::new(Code::default(), "combined"));
        for component in components {
            let component = component.map(|index| {
                let component = symbols.find_at(index).expect("is there");
                component.as_path().expect("is a path symbol")
            });
            symbols
                .add_area_component(id, Component::Public(component))
                .expect("is no cycle");
        }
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
    let line = symbols.add_line_symbol(LineSymbol::new(Code::new(101, 0, 0), "line"));
    let empty =
        symbols.add_combined_line_symbol(CombinedLineSymbol::new(Code::new(102, 0, 0), "empty"));
    let combined =
        symbols.add_combined_line_symbol(CombinedLineSymbol::new(Code::new(103, 0, 0), "combined"));
    for component in [
        Component::Public(Some(empty.into())),
        Component::Public(Some(line.into())),
    ] {
        symbols
            .add_line_component(combined, component)
            .expect("is no cycle");
    }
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
