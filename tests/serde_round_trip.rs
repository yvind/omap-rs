//! Each set serializes as its slot-keyed values plus the order those slots
//! appear in, so a handle carries its own generation and round-trips verbatim.
//! The checks that matter are that every reference in a map survives a serde
//! round trip, and that a handle taken beforehand still resolves against the
//! restored map.

#![cfg(feature = "serde")]

mod common;

use common::{TestResult, sample_map};
use omap::Omap;

/// The sample map, and the bundled files when their format is compiled in.
fn corpus() -> TestResult<Vec<(&'static str, Omap)>> {
    Ok(vec![
        ("sample", sample_map()?),
        #[cfg(feature = "xml")]
        (
            "isom_15000",
            omap::xml::read(include_bytes!("../src/default_maps/isom_15000.omap").as_slice())?,
        ),
        #[cfg(feature = "xml")]
        (
            "issprom_4000",
            omap::xml::read(include_bytes!("../src/default_maps/issprom_4000.omap").as_slice())?,
        ),
        #[cfg(feature = "xml")]
        (
            "from_path",
            omap::xml::read(include_bytes!("../example_data/from_path.omap").as_slice())?,
        ),
    ])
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
    use omap::symbols::{Component, Symbol, SymbolId};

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
                    .map(|component| match component {
                        Component::Public(id) => id.map(SymbolId::from),
                        Component::Private(_) => None,
                    })
                    .collect(),
                Symbol::CombinedLine(combined) => combined
                    .components()
                    .map(|component| match component {
                        Component::Public(id) => id.map(SymbolId::from),
                        Component::Private(_) => None,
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
    for (name, map) in corpus()? {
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

#[test]
fn hidden_objects_and_tags_survive() -> TestResult {
    let mut map = sample_map()?;
    let object = map.iter_all_objects_mut().next().expect("has an object");
    object.metadata_mut().is_hidden = true;
    let _old = object
        .metadata_mut()
        .tags
        .insert("key".to_owned(), "value".to_owned());

    let json = serde_json::to_string(&map).expect("serialize");
    let restored: Omap = serde_json::from_str(&json).expect("deserialize");

    assert!(map.iter_all_objects().eq(restored.iter_all_objects()));
    Ok(())
}

/// A handle carries its own slot generation, so the handle you held before a
/// round trip must still resolve afterwards — not merely some handle at the
/// same index.
#[test]
fn handles_resolve_to_the_same_symbols_after_a_round_trip() -> TestResult {
    for (name, map) in corpus()? {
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
                "{name}: a handle must keep its position across a round trip"
            );
        }
    }
    Ok(())
}

/// A removal leaves a gap in the slot keys. Nothing needs compacting away: the
/// gap round-trips, the survivors keep their handles, and the removed symbol
/// stays removed.
#[test]
fn a_removal_survives_a_round_trip_without_pruning() -> TestResult {
    let mut map = sample_map()?;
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
