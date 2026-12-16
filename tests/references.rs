//! References to colors and symbols that were removed, or are of another map.

#![cfg(any(feature = "xml", feature = "ocd"))]

mod common;

use common::{TestResult, sample_map};
use omap::format;
use omap::geo_types::Point;
use omap::objects::PointObject;
use omap::symbols::PointSymbol;

#[test]
fn a_map_with_a_symbol_of_another_map_is_not_written() -> TestResult {
    let mut map = sample_map()?;
    let foreign = sample_map()?
        .symbol_set
        .add(PointSymbol::new(omap::Code::default(), "dot"));
    map.parts
        .get_mut(0)
        .expect("has a part")
        .add_object(PointObject::new(Some(foreign), Point::new(1., 2.)));
    for format in format::all() {
        assert!(format.write(&map, &mut Vec::new()).is_err());
    }

    map.prune_dangling_references();
    for format in format::all() {
        assert!(format.write(&map, &mut Vec::new()).is_ok());
    }
    Ok(())
}

#[test]
fn a_map_with_removed_symbols_and_colors_is_written_as_pruned() -> TestResult {
    let mut map = sample_map()?;
    let color = map.color_set.at(0).expect("has a color").id();
    let symbol = map.symbol_set.at(0).expect("has a symbol").id();
    let _removed = map.color_set.remove(color);
    let _removed = map.symbol_set.remove(symbol);
    let mut pruned = map.clone();
    pruned.prune_dangling_references();

    for format in format::all() {
        let written = |map| -> TestResult<Vec<u8>> {
            let mut bytes = Vec::new();
            let _warnings = format.write(map, &mut bytes)?;
            Ok(bytes)
        };
        assert_eq!(
            written(&map)?,
            written(&pruned)?,
            "{:?}",
            format.extensions()
        );
    }
    Ok(())
}
