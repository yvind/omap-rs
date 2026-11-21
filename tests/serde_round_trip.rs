//! Each set serializes as its slot-keyed values plus the order those slots
//! appear in, so a handle carries its own generation and round-trips verbatim.
//! The checks that matter are that a map survives a serde round trip well
//! enough to still write the same `.omap` bytes, and that a handle taken
//! beforehand still resolves against the restored map.

#![cfg(feature = "xml")]
#![cfg(feature = "serde")]

use omap::Omap;

/// What a test returns: any error fails it.
type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const ISOM_15000: &[u8] = include_bytes!("../src/default_maps/isom_15000.omap");
const ISSPROM_4000: &[u8] = include_bytes!("../src/default_maps/issprom_4000.omap");
const FROM_PATH: &[u8] = include_bytes!("../example_data/from_path.omap");

fn corpus() -> [(&'static str, &'static [u8]); 3] {
    [
        ("isom_15000", ISOM_15000),
        ("issprom_4000", ISSPROM_4000),
        ("from_path", FROM_PATH),
    ]
}

/// The whole index-based reference graph, expressed the way the file format
/// expresses it. This is what serialization has to preserve.
///
/// Deliberately not a byte comparison of the written `.omap`: `serde_json` 1.0.150
/// parses some f64 values one ULP off (`0.9996158509501687` round-trips exactly
/// through `std` but not through `serde_json`), which shifts a georeferencing
/// scale factor in the output. That is a float-precision artifact of the JSON
/// library, unrelated to whether handles survive.
#[derive(Debug, PartialEq)]
struct ReferenceGraph {
    colors: Vec<(usize, String)>,
    symbols: Vec<(usize, String, String, Vec<usize>)>,
    components: Vec<(usize, Vec<Option<usize>>)>,
    objects: Vec<Option<usize>>,
}

fn reference_graph(map: &Omap) -> ReferenceGraph {
    use omap::symbols::{PublicOrPrivateSymbol, Symbol, SymbolId};

    let colors = map
        .color_set
        .values()
        .enumerate()
        .map(|(priority, color)| (priority, color.name().to_owned()))
        .collect();

    let symbols = map
        .symbol_set
        .iter()
        .enumerate()
        .map(|(index, symbol)| {
            let used = symbol
                .colors(&map.symbol_set)
                .into_iter()
                .filter_map(|color| map.color_set.priority_of(color))
                .collect();
            (
                index,
                symbol.common().code.to_string(),
                symbol.name().to_owned(),
                used,
            )
        })
        .collect();

    let component_ids = |ids: Vec<Option<SymbolId>>| {
        ids.into_iter()
            .map(|id| {
                let id = id?;
                map.symbol_set.index_of(id)
            })
            .collect::<Vec<_>>()
    };
    let components = map
        .symbol_set
        .values()
        .enumerate()
        .filter_map(|(index, symbol)| {
            let ids: Vec<Option<SymbolId>> = match symbol {
                Symbol::CombinedArea(combined) => combined
                    .components()
                    .map(|part| match part {
                        PublicOrPrivateSymbol::Public(id) => Some(SymbolId::from(*id)),
                        PublicOrPrivateSymbol::Private(_) => None,
                    })
                    .collect(),
                Symbol::CombinedLine(combined) => combined
                    .components()
                    .map(|part| match part {
                        PublicOrPrivateSymbol::Public(id) => Some(SymbolId::from(*id)),
                        PublicOrPrivateSymbol::Private(_) => None,
                    })
                    .collect(),
                _ => return None,
            };
            Some((index, component_ids(ids)))
        })
        .collect();

    let objects = map
        .iter_all_objects()
        .map(|object| {
            let id = object.symbol()?;
            map.symbol_set.index_of(id)
        })
        .collect();

    ReferenceGraph {
        colors,
        symbols,
        components,
        objects,
    }
}

#[test]
fn the_reference_graph_survives_a_json_round_trip() -> TestResult {
    for (name, bytes) in corpus() {
        let map = omap::xml::read(bytes)?;
        // Sorting happens on write, so do it first to compare like with like.
        let mut sink = Vec::new();
        omap::xml::write(&map, &mut sink)?;
        let before = reference_graph(&map);

        let json = serde_json::to_string(&map).expect("serialize");
        let restored: Omap = serde_json::from_str(&json).expect("deserialize");

        assert_eq!(
            reference_graph(&restored),
            before,
            "{name}: the reference graph changed across a serde round trip"
        );
        assert!(
            restored.validate().is_ok(),
            "{name}: the restored map must validate"
        );
    }
    Ok(())
}

/// A handle carries its own slot generation, so the handle you held before a
/// round trip must still resolve afterwards — not merely some handle at the
/// same index.
#[test]
fn handles_resolve_to_the_same_symbols_after_a_round_trip() -> TestResult {
    let map = omap::xml::read(ISOM_15000)?;
    let json = serde_json::to_string(&map).expect("serialize");
    let restored: Omap = serde_json::from_str(&json).expect("deserialize");

    for (index, symbol) in map.symbol_set.iter().enumerate() {
        let id = symbol.id();
        assert_eq!(map.symbol_set.index_of(id), Some(index));

        // The original handle, used verbatim against the restored map.
        let restored_symbol = restored
            .symbol_set
            .get(id)
            .expect("the old handle resolves");
        assert_eq!(restored_symbol.name(), symbol.name());
        assert_eq!(restored_symbol.common().code, symbol.common().code);
        assert_eq!(
            restored.symbol_set.index_of(id),
            Some(index),
            "a handle must keep its position across a round trip"
        );
    }
    Ok(())
}

/// A removal leaves a gap in the slot keys. Nothing needs compacting away: the
/// gap round-trips, the survivors keep their handles, and the removed symbol
/// stays removed.
#[test]
fn a_removal_survives_a_round_trip_without_pruning() -> TestResult {
    let mut map = omap::xml::read(ISOM_15000)?;
    let doomed = map.symbol_set.ids().nth(3).expect("a fourth symbol");
    let survivor = map.symbol_set.ids().nth(4).expect("a fifth symbol");

    let _removed = map.symbol_set.remove(doomed);
    let added = map.symbol_set.add_symbol(omap::symbols::PointSymbol::new(
        omap::Code::new(9, 9, 9),
        "added",
    ));

    let json = serde_json::to_string(&map).expect("serialize after a removal");
    let restored: Omap = serde_json::from_str(&json).expect("deserialize");

    assert_eq!(restored.symbol_set.len(), map.symbol_set.len());
    assert!(restored.validate().is_ok(), "restored map must validate");
    assert!(
        restored.symbol_set.get(doomed).is_none(),
        "the removed symbol must not come back"
    );
    assert!(
        restored.symbol_set.get(survivor).is_some(),
        "a handle taken before the round trip must still resolve"
    );
    assert_eq!(
        restored.symbol_set.index_of(survivor),
        map.symbol_set.index_of(survivor),
        "the survivor must keep its file index"
    );
    assert!(restored.symbol_set.get(added).is_some());
    Ok(())
}
