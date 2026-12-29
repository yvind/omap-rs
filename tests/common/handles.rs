//! Comparing values of different maps, whose handles always differ.

use std::collections::HashMap;
use std::fmt::Debug;

use omap::Omap;

/// `value`, of `map`, as text that names colors and symbols by their places in
/// `map`.
pub fn by_place(map: &Omap, value: &impl Debug) -> String {
    let colors = map
        .color_set
        .iter()
        .map(|color| format!("{:?}", color.id()));
    let symbols = map
        .symbol_set
        .iter()
        .map(|symbol| format!("{:?}", symbol.id()));
    let places = colors.enumerate().chain(symbols.enumerate());
    let places: HashMap<String, usize> = places
        .map(|(place, id)| (key_after(&id).0.to_owned(), place))
        .collect();

    let text = format!("{value:?}");
    let mut parts = text.split("Key { ");
    let mut by_place = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (key, rest) = part.split_once(" }").expect("a key ends");
        match places.get(key) {
            Some(place) => by_place.push_str(&place.to_string()),
            None => by_place.push_str("gone"),
        }
        by_place.push_str(rest);
    }
    by_place
}

/// The key in the text of a handle.
fn key_after(id: &str) -> (&str, &str) {
    let (_, key) = id.split_once("Key { ").expect("a handle has a key");
    key.split_once(" }").expect("a key ends")
}
