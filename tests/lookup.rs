//! Every lookup hands back a `SymbolRef`: the symbol for reading, the handle
//! for storing, and narrowing through `TryFrom` or the `as_*` helpers.

mod common;

use common::{TestResult, erosion_gully, sample_map};
use omap::{
    Code,
    colors::{ColorId, ColorKind, MixedColorId, SpotColorId},
    symbols::{
        LinePathSymbolId, LineSymbolId, PathSymbolId, PointSymbolId, Symbol, SymbolId, SymbolKind,
    },
};

#[test]
fn every_key_finds_the_same_symbol() -> TestResult {
    let map = sample_map()?;
    let symbols = &map.symbol_set;
    let found = symbols.find_by_code(erosion_gully()).expect("is there");
    assert_eq!(found.code(), erosion_gully());

    let index = symbols.index_of(found.id()).expect("is there");
    for other in [
        symbols.get(found.id()),
        symbols.find_by_name(found.name()),
        symbols.find_at(index),
    ] {
        assert_eq!(other.expect("is there").id(), found.id());
    }

    assert!(symbols.find_by_code(Code::new(9999, 0, 0)).is_none());
    assert!(symbols.find_by_name("no such symbol").is_none());
    assert!(symbols.find_at(symbols.len()).is_none());
    Ok(())
}

#[test]
fn a_symbol_narrows_only_to_its_own_kinds() -> TestResult {
    let map = sample_map()?;
    let found = map
        .symbol_set
        .find_by_code(erosion_gully())
        .expect("is there");
    assert!(matches!(found.symbol(), Symbol::Line(_)));

    assert_eq!(found.as_line(), Some(LineSymbolId::try_from(found)?));
    assert_eq!(
        found.as_line_path(),
        Some(LinePathSymbolId::try_from(found)?)
    );
    assert_eq!(found.as_path(), Some(PathSymbolId::try_from(found)?));
    for id in [
        found.as_line().map(SymbolId::from),
        found.as_line_path().map(SymbolId::from),
        found.as_path().map(SymbolId::from),
        Some(SymbolId::try_from(found)?),
    ] {
        assert_eq!(id, Some(found.id()));
    }

    assert!(found.as_point().is_none());
    assert!(found.as_text().is_none());
    assert!(found.as_area().is_none());
    assert!(found.as_combined_line().is_none());
    assert!(matches!(
        PointSymbolId::try_from(found),
        Err(omap::Error::SymbolKindMismatch {
            expected: &[SymbolKind::Point],
            found: SymbolKind::Line,
        })
    ));
    Ok(())
}

#[test]
fn colors_are_found_and_narrowed_the_same_way() -> TestResult {
    let map = sample_map()?;
    let find = |name| map.color_set.find_by_name(name).expect("is there");
    let (spot, mixed) = (find("Brown"), find("Light brown"));
    assert_eq!((spot.name(), mixed.name()), ("Brown", "Light brown"));

    for color in [spot, mixed] {
        let found = map.color_set.get(color.id()).expect("is there");
        assert_eq!(found.id(), color.id());
        assert_eq!(ColorId::try_from(color)?, color.id());
    }
    assert_eq!(spot.as_spot(), Some(SpotColorId::try_from(spot)?));
    assert_eq!(mixed.as_mixed(), Some(MixedColorId::try_from(mixed)?));
    assert_eq!(spot.as_spot().map(ColorId::from), Some(spot.id()));
    assert_eq!(mixed.as_mixed().map(ColorId::from), Some(mixed.id()));
    assert!(spot.as_mixed().is_none());
    assert!(matches!(
        MixedColorId::try_from(spot),
        Err(omap::Error::ColorKindMismatch {
            expected: &[ColorKind::Mixed],
            found: ColorKind::Spot,
        })
    ));
    Ok(())
}
