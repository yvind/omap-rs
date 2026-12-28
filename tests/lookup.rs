//! Finding symbols and colors, and narrowing their handles to a kind.

mod common;

use common::{TestResult, erosion_gully, sample_map};
use omap::{
    Code,
    colors::{ColorId, ColorKind, MixedColorId, SpotColorId},
    symbols::{
        AreaSymbolId, CombinedLineSymbolId, LinePathSymbolId, LineSymbolId, PathSymbolId,
        PointSymbolId, SymbolId, TextSymbolId,
    },
};

#[test]
fn every_key_finds_the_same_symbol() -> TestResult {
    let map = sample_map()?;
    let symbols = &map.symbol_set;
    let found = symbols.find_by_code(erosion_gully()).expect("is there");
    assert_eq!(found.code(), erosion_gully());

    let index = symbols.position(found.id()).expect("is there");
    assert_eq!(symbols.get(found.id()), Some(found.value()));
    for other in [symbols.find_by_name(found.name()), symbols.at(index)] {
        assert_eq!(other.expect("is there").id(), found.id());
    }

    assert!(symbols.find_by_code(Code::new(9999, 0, 0)).is_none());
    assert!(symbols.find_by_name("no such symbol").is_none());
    assert!(symbols.at(symbols.len()).is_none());
    Ok(())
}

#[test]
fn a_line_narrows_to_every_handle_that_may_name_a_line_and_no_other() -> TestResult {
    let map = sample_map()?;
    let gully = map
        .symbol_set
        .find_by_code(erosion_gully())
        .expect("the sample has an erosion gully");

    assert_eq!(gully.common().code, erosion_gully());
    let line: LineSymbolId = gully.narrow().expect("a line");
    let line_path: LinePathSymbolId = gully.narrow().expect("a line");
    let path: PathSymbolId = gully.narrow().expect("a line");
    assert_eq!(SymbolId::from(line), gully.id());
    assert_eq!(SymbolId::from(line_path), gully.id());
    assert_eq!(SymbolId::from(path), gully.id());

    assert!(gully.narrow::<PointSymbolId>().is_none());
    assert!(gully.narrow::<TextSymbolId>().is_none());
    assert!(gully.narrow::<AreaSymbolId>().is_none());
    assert!(gully.narrow::<CombinedLineSymbolId>().is_none());
    Ok(())
}

#[test]
fn a_narrowed_color_handle_names_the_same_color() -> TestResult {
    let map = sample_map()?;
    let spot = map
        .color_set
        .iter()
        .find(|color| color.kind() == ColorKind::Spot)
        .expect("the sample has a spot color");
    let mixed = map
        .color_set
        .iter()
        .find(|color| color.kind() == ColorKind::Mixed)
        .expect("the sample has a mixed color");

    let spot_id: SpotColorId = spot.narrow().expect("a spot color");
    let mixed_id: MixedColorId = mixed.narrow().expect("a mixed color");
    assert_eq!(ColorId::from(spot_id), spot.id());
    assert_eq!(ColorId::from(mixed_id), mixed.id());
    assert_eq!(spot.narrow::<MixedColorId>(), None);
    Ok(())
}
