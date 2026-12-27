//! Reading map parts.

#![cfg(feature = "xml")]

use std::num::NonZeroU32;

use omap::Omap;
use omap::parts::MapPart;

fn empty_map() -> Omap {
    Omap::new(NonZeroU32::new(10_000).expect("nonzero"))
}

#[test]
fn parts_after_an_unknown_element_are_read() {
    let mut map = empty_map();
    map.parts.push(MapPart::new("Second"));
    let mut bytes = Vec::new();
    omap::xml::write(&map, &mut bytes).expect("writes");
    let text = String::from_utf8(bytes).expect("utf-8");
    let first_part = text.find("<part ").expect("a part is written");
    let text = format!(
        "{}<unknown><child/></unknown>{}",
        &text[..first_part],
        &text[first_part..]
    );

    let read = omap::xml::read(text.as_bytes()).expect("reads");

    assert_eq!(read.parts.len(), 2);
}
