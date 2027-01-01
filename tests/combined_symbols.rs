//! Combined symbols read back from a file.

#![cfg(feature = "xml")]

use std::fmt::Write as _;

use omap::geo_types::LineString;
use omap::objects::LineObject;
use omap::symbols::{
    AreaSymbol, CombinedAreaSymbol, Component, LineSymbol, PointSymbol, Symbol, SymbolId,
    SymbolKind,
};
use omap::{Code, Omap, xml};

/// The file does not say which kind it is, so what it is made of decides.
#[test]
fn a_combined_symbol_is_a_line_only_if_it_is_made_of_lines() {
    use SymbolKind::{Area, CombinedArea, CombinedLine, Line};
    // The components of each combined symbol, by index. `None` was removed.
    let combined: [(&[Option<usize>], SymbolKind); 6] = [
        (&[Some(0)], CombinedLine),
        (&[Some(1)], CombinedArea),
        (&[Some(0), Some(1)], CombinedArea),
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

    let read = xml::read(bytes.as_slice()).expect("reads").map;

    let kinds: Vec<_> = read.symbol_set.values().map(Symbol::kind).collect();
    let expected = combined.map(|(_, kind)| kind);
    assert_eq!(kinds, [&[Line, Area], expected.as_slice()].concat());
}

/// Mapper allows it, but the map does not.
#[test]
fn a_combined_symbol_in_another_is_replaced_by_its_parts() {
    let mut map = Omap::new(omap::Standard::Isom15000.scale_denominator());
    map.symbol_set.add(LineSymbol::new(Code::default(), "line"));
    let mut file = Vec::new();
    xml::write(&map, &mut file).expect("writes");
    let file = String::from_utf8(file).expect("is UTF-8");
    // The combined symbols with these parts come after the line, from 1.
    let read = |combined: &[&[usize]]| {
        let mut symbols = String::new();
        for (index, parts) in combined.iter().enumerate() {
            let id = index + 1;
            write!(symbols, r#"<symbol type="16" id="{id}"><combined_symbol>"#).expect("writes");
            for part in *parts {
                write!(symbols, r#"<part symbol="{part}"/>"#).expect("writes");
            }
            symbols.push_str(r#"<part private="true"><symbol type="2"/></part>"#);
            symbols.push_str("</combined_symbol></symbol>");
        }
        let file = file.replace("</symbols>", &format!("{symbols}</symbols>"));
        xml::read(file.as_bytes())
    };

    // The last of them comes after the one it is a part of.
    let reading = read(&[&[0, 2], &[3], &[0]]).expect("reads");
    let issues: Vec<_> = reading.warnings.iter().map(ToString::to_string).collect();
    assert_eq!(issues.len(), 1, "both have the same code: {issues:?}");
    let set = &reading.map.symbol_set;
    let line = set.at(0).expect("the line").narrow();
    let public = Component::Public(line);
    let own = Component::Private(LineSymbol::new(Code::default(), ""));
    let expected = [
        // Its own line, then the parts of 2 with those of 3 in them, then its own.
        vec![&public, &public, &own, &own, &own],
        vec![&public, &own, &own],
        vec![&public, &own],
    ];
    for (symbol, expected) in set.values().skip(1).zip(expected) {
        let Symbol::CombinedLine(symbol) = symbol else {
            panic!("not a combined line");
        };
        let kinds = |parts: Vec<&Component<_, LineSymbol>>| -> Vec<bool> {
            let parts = parts.into_iter();
            parts
                .map(|part| matches!(part, Component::Public(id) if *id == line))
                .collect()
        };
        assert_eq!(kinds(symbol.components.iter().collect()), kinds(expected));
    }

    assert!(matches!(
        read(&[&[2], &[1]]),
        Err(xml::Error::Domain(omap::Error::Cycle))
    ));
    assert!(matches!(read(&[&[9]]), Err(xml::Error::UnknownSymbol(9))));
    // Each has the one after it twice, which would take all memory.
    let doubled: Vec<[usize; 2]> = (1..24).map(|index| [index + 1; 2]).collect();
    let doubled: Vec<&[usize]> = doubled.iter().map(|parts| &parts[..]).collect();
    let doubled = [doubled, vec![&[0]]].concat();
    assert!(matches!(read(&doubled), Err(xml::Error::Malformed(_))));
}

/// A handle that cannot name the new kind stops resolving, and is written as
/// none rather than as a symbol the object cannot use.
#[test]
fn changing_a_symbol_to_another_kind_leaves_its_objects_without_one() {
    let mut map = Omap::new(omap::Standard::Isom15000.scale_denominator());
    let line = map.symbol_set.add(LineSymbol::new(Code::default(), "line"));
    map.add_object(LineObject::new(
        Some(line.into()),
        LineString::from(vec![(0., 0.), (1., 1.)]),
    ));

    *map.symbol_set
        .get_mut(SymbolId::from(line))
        .expect("was added") = PointSymbol::new(Code::default(), "point").into();

    assert!(map.symbol_set.get(line).is_none());
    let mut bytes = Vec::new();
    xml::write(&map, &mut bytes).expect("writes");
    let read = xml::read(bytes.as_slice()).expect("reads back").map;
    assert_eq!(
        read.objects
            .values()
            .next()
            .and_then(|object| object.symbol()),
        None
    );
}
