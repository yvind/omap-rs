//! What a format has no place for is reported when a map is written, and what it
//! has is kept.

#![cfg(any(feature = "xml", feature = "ocd"))]

#[cfg(feature = "ocd")]
#[path = "../common/handles.rs"]
mod handles;
#[cfg(feature = "xml")]
mod mapper;
#[cfg(feature = "ocd")]
mod ocad;

use omap::objects::MapObject;
use omap::symbols::Symbol;
use omap::{Code, NonNegativeF64, Omap, format};

fn mm(value: f64) -> NonNegativeF64 {
    NonNegativeF64::clamped_from(value)
}

fn code() -> Code {
    Code::new(101, 0, 0)
}

fn empty_map() -> Omap {
    Omap::new(std::num::NonZeroU32::new(10_000).expect("not zero"))
}

fn add(map: &mut Omap, object: impl Into<MapObject>) {
    let part = map.parts.get_mut(0).expect("a map has a part");
    part.add_object(object);
}

/// `map` written to a file with `extension` and read again, and the warnings of
/// writing it.
fn through(extension: &str, map: &Omap) -> (Omap, Vec<String>) {
    let format = format::for_path(format!("map.{extension}")).expect("a format");
    let mut written = Vec::new();
    let warnings = format.write(map, &mut written).expect("writes");
    let reading = format.read(&mut written.as_slice()).expect("reads");
    assert_eq!(reading.warnings, [], "of reading what was written");
    let warnings = warnings.iter().map(ToString::to_string).collect();
    (reading.map, warnings)
}

/// `symbol`, as the only one of `map`, through a file with `extension`.
fn symbol_through(extension: &str, symbol: impl Into<Symbol>, map: &Omap) -> (Symbol, Vec<String>) {
    let mut map = map.clone();
    let _id = map.symbol_set.add(symbol.into());
    let (map, warnings) = through(extension, &map);
    assert_eq!(map.symbol_set.len(), 1);
    let symbol = map.symbol_set.values().next().expect("has a symbol");
    (symbol.clone(), warnings)
}

#[track_caller]
fn assert_warns(warnings: &[String], expected: &[&str]) {
    assert_eq!(warnings.len(), expected.len(), "{warnings:?}");
    for (warning, expected) in warnings.iter().zip(expected) {
        assert!(warning.contains(expected), "{warning:?}, not {expected:?}");
    }
}
