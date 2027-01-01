//! Symbols, colors and objects refer to each other by handle, so a map is only
//! restored if every value is back under the same handle, in the same order.

#![cfg(feature = "serde")]

mod common;

use common::{TestResult, sample_map};
use omap::{Entry, NonNegativeF64, Omap, PositiveF64, UnitF64, objects::BezierPath};

/// The sample map, and the bundled files when their format is compiled in.
fn corpus() -> TestResult<Vec<(&'static str, Omap)>> {
    Ok(vec![
        ("sample", sample_map()?),
        #[cfg(feature = "xml")]
        (
            "isom_15000",
            omap::xml::read(include_bytes!("../src/default_maps/isom_15000.omap").as_slice())?.map,
        ),
        #[cfg(feature = "xml")]
        (
            "issprom_4000",
            omap::xml::read(include_bytes!("../src/default_maps/issprom_4000.omap").as_slice())?
                .map,
        ),
        #[cfg(feature = "xml")]
        (
            "from_path",
            omap::xml::read(include_bytes!("../example_data/from_path.omap").as_slice())?.map,
        ),
    ])
}

#[test]
fn a_map_is_restored_with_its_handles_and_order() -> TestResult {
    let mut all = corpus()?;
    let tags = all[0]
        .1
        .objects
        .values_mut()
        .next()
        .expect("has an object")
        .tags_mut();
    let _old = tags.insert("key".to_owned(), "value".to_owned());

    for (name, map) in all {
        let json = serde_json::to_string(&map)?;
        let restored: Omap = serde_json::from_str(&json)?;

        let (colors, symbols) = (&restored.color_set, &restored.symbol_set);
        assert!(
            map.color_set
                .iter()
                .map(Entry::id)
                .eq(colors.iter().map(Entry::id)),
            "{name}"
        );
        assert!(map.color_set.values().eq(colors.values()), "{name}");
        assert!(
            map.symbol_set
                .iter()
                .map(Entry::id)
                .eq(symbols.iter().map(Entry::id)),
            "{name}"
        );
        assert!(map.symbol_set.values().eq(symbols.values()), "{name}");
        let objects = restored.objects.values();
        assert!(map.objects.values().eq(objects), "{name}");
        assert_eq!(map.geo_referencing, restored.geo_referencing, "{name}");
        assert!(restored.validate().is_ok(), "{name}");
    }
    Ok(())
}

#[test]
fn invalid_values_are_not_read() -> TestResult {
    assert!(serde_json::from_str::<UnitF64>("1.5").is_err());
    assert!(serde_json::from_str::<PositiveF64>("0.0").is_err());
    assert!(serde_json::from_str::<NonNegativeF64>("-1.0").is_err());

    let line = geo_types::LineString::from(vec![(0., 0.), (1., 0.)]);
    let mut path = serde_json::to_value(BezierPath::from(line))?;
    assert!(serde_json::from_value::<BezierPath>(path.clone()).is_ok());
    path["vertex_marks"] = serde_json::json!([]);
    assert!(serde_json::from_value::<BezierPath>(path).is_err());
    Ok(())
}
