//! Parts: a map always has one, one of them is current, and removing or
//! merging parts takes their objects along.

#![cfg(feature = "xml")]

use std::num::NonZeroU32;

use geo_types::Point;
use omap::objects::{MapObject, ObjectId, PointObject};
use omap::parts::{MapPart, MapPartId};
use omap::symbols::PointSymbol;
use omap::{Error, Omap, Standard, ValidationError};

fn point(x: f64) -> PointObject {
    PointObject::new(None, Point::new(x, 0.))
}

fn empty_map() -> Omap {
    Omap::new(NonZeroU32::new(10_000).expect("nonzero"))
}

fn xs<'a>(objects: impl Iterator<Item = &'a MapObject>) -> Vec<f64> {
    objects
        .filter_map(|object| match object {
            MapObject::Point(point) => Some(point.geometry.x()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_last_part_cannot_be_removed() {
    let mut map = empty_map();
    let only = map.parts.first().id();

    assert!(matches!(map.remove_part(only), Err(Error::LastPart)));
    assert_eq!(map.parts.len(), 1);
    assert!(map.parts.contains(only));
}

#[test]
fn removing_a_part_takes_its_objects() {
    let mut map = empty_map();
    let first = map.parts.first().id();
    let second = map.parts.add(MapPart::new("Second"));
    let kept = map
        .add_object_to(second, point(1.))
        .expect("the part is in the map");
    let _gone = map
        .add_object_to(first, point(2.))
        .expect("the part is in the map");

    let (part, objects) = map.remove_part(first).expect("not the last");

    assert_eq!(part.name, "Map");
    assert_eq!(xs(objects.iter()), [2.]);
    assert_eq!(map.parts.first().id(), second);
    assert_eq!(map.objects.len(), 1);
    assert!(map.objects.contains(kept));
    assert!(matches!(map.remove_part(second), Err(Error::LastPart)));
}

#[test]
fn merging_moves_the_objects_keeps_their_handles_and_keeps_the_target() {
    let mut map = empty_map();
    let into = map.parts.first().id();
    let from = map.parts.add(MapPart::new("Second"));
    let third = map.parts.add(MapPart::new("Third"));
    let _id = map
        .add_object_to(into, point(1.))
        .expect("the part is in the map");
    let moved = map
        .add_object_to(from, point(2.))
        .expect("the part is in the map");

    map.merge_parts(into, from).expect("two parts of the map");

    assert_eq!(map.parts.len(), 2);
    assert!(!map.parts.contains(from));
    assert_eq!(map.parts.position(into), Some(0));
    assert_eq!(map.parts.position(third), Some(1));
    assert_eq!(
        map.parts.get(into).map(|part| part.name.as_str()),
        Some("Map")
    );
    assert_eq!(
        xs(map.objects.iter_in(into).map(|entry| entry.value())),
        [1., 2.]
    );
    assert_eq!(
        map.objects.part_of(moved),
        Some(into),
        "the handle survives"
    );
}

#[test]
fn merging_a_part_with_itself_or_a_missing_part_changes_nothing() {
    let mut map = empty_map();
    let first = map.parts.first().id();
    let in_first = map.add_object(point(1.));
    let gone = map.parts.add(MapPart::new("Gone"));
    let _removed = map.remove_part(gone).expect("not the last");

    map.merge_parts(first, first)
        .expect("merging a part into itself");
    for (into, from) in [(first, gone), (gone, first)] {
        assert!(matches!(map.merge_parts(into, from), Err(Error::NotFound)));
    }
    assert!(map.parts.contains(first));
    assert_eq!(map.objects.part_of(in_first), Some(first));
}

#[test]
fn an_object_in_a_missing_part_fails_validation_and_is_pruned() {
    let mut map = empty_map();
    let before = map.parts.clone();
    let second = map.parts.add(MapPart::new("Second"));
    let stray = map
        .add_object_to(second, point(1.))
        .expect("the part is in the map");
    // Restoring only the parts from an earlier snapshot leaves the object in
    // a part the map no longer has.
    map.parts = before;

    assert_eq!(
        map.validate(),
        Err(ValidationError::ObjectInMissingPart { object_index: 0 })
    );
    map.prune_dangling_references();

    assert!(!map.objects.contains(stray));
    assert!(map.validate().is_ok());
}

#[test]
fn a_file_without_parts_reads_as_one_empty_part() {
    let mut written = Vec::new();
    omap::xml::write(&Omap::from_standard(Standard::Isom15000), &mut written).expect("writes");
    let text = String::from_utf8(written).expect("utf-8");
    let start = text.find("<parts").expect("has parts");
    let end = text.find("</parts>").expect("has parts") + "</parts>".len();
    let without = format!(
        "{}<parts count=\"0\" current=\"0\"></parts>{}",
        &text[..start],
        &text[end..]
    );

    let mut map = omap::xml::read(without.as_bytes()).expect("reads").map;

    assert_eq!(map.parts.len(), 1);
    assert!(map.objects.is_empty());
    let id = map.parts.first().id();
    let point = map
        .add_object_to(id, point(1.))
        .expect("the part is in the map");
    assert_eq!(map.objects.part_of(point), Some(id));
}

#[test]
fn objects_are_written_in_their_parts_and_read_back_there() {
    let mut map = empty_map();
    let first = map.parts.first().id();
    let second = map.parts.add(MapPart::new("Second"));
    let _id = map
        .add_object_to(second, point(2.))
        .expect("the part is in the map");
    let _id = map
        .add_object_to(first, point(1.))
        .expect("the part is in the map");
    let _id = map
        .add_object_to(second, point(3.))
        .expect("the part is in the map");

    let mut bytes = Vec::new();
    omap::xml::write(&map, &mut bytes).expect("writes");
    let read = omap::xml::read(bytes.as_slice()).expect("reads").map;

    let names: Vec<_> = read.parts.values().map(|part| part.name.as_str()).collect();
    assert_eq!(names, ["Map", "Second"]);
    let in_part = |position: usize| {
        let part = read.parts.at(position).expect("a part").id();
        xs(read.objects.iter_in(part).map(|entry| entry.value()))
    };
    assert_eq!(in_part(0), [1.]);
    assert_eq!(in_part(1), [2., 3.]);
}

#[cfg(feature = "serde")]
#[test]
fn deserializing_a_map_without_parts_fails() {
    use omap::parts::MapParts;

    let mut json = serde_json::to_value(&empty_map().parts).expect("serializes");
    json["parts"]["items"] = serde_json::json!([]);

    let error = serde_json::from_value::<MapParts>(json).expect_err("no parts");

    assert!(
        error.to_string().contains("at least one part"),
        "refused for having no parts, not for its shape: {error}"
    );
}

#[test]
fn new_objects_go_to_the_current_part() {
    let mut map = empty_map();
    let first = map.parts.first().id();
    let second = map.parts.add(MapPart::new("Second"));
    assert_eq!(
        map.parts.current(),
        first,
        "a new map starts on its first part"
    );

    let in_first = map.add_object(point(1.));
    map.parts.set_current(second).expect("a part here");
    let in_second = map.add_object(point(2.));

    assert_eq!(map.objects.part_of(in_first), Some(first));
    assert_eq!(map.objects.part_of(in_second), Some(second));
}

#[test]
fn a_part_from_another_map_cannot_be_made_current() {
    let mut map = empty_map();
    let other = empty_map();

    assert!(matches!(
        map.parts.set_current(other.parts.first().id()),
        Err(Error::NotFound)
    ));
    assert_eq!(map.parts.current(), map.parts.first().id());
}

#[test]
fn merging_the_current_part_makes_the_target_current() {
    let mut map = empty_map();
    let second = map.parts.add(MapPart::new("Second"));
    let third = map.parts.add(MapPart::new("Third"));
    map.parts.set_current(second).expect("a part here");

    map.merge_parts(third, second).expect("both are in the map");

    assert_eq!(map.parts.current(), third, "not the part before it");
}

#[test]
fn merging_all_parts_leaves_the_remaining_part_current() {
    let mut map = empty_map();
    let first = map.parts.first().id();
    let second = map.parts.add(MapPart::new("Second"));
    map.parts.set_current(second).expect("a part here");

    map.merge_all_parts(None);

    assert_eq!(map.parts.current(), first);
}

#[test]
fn the_current_part_is_written_and_read_back() {
    let mut map = empty_map();
    let _second = map.parts.add(MapPart::new("Second"));
    let third = map.parts.add(MapPart::new("Third"));
    map.parts.set_current(third).expect("a part here");

    let mut bytes = Vec::new();
    omap::xml::write(&map, &mut bytes).expect("writes");
    assert!(
        String::from_utf8_lossy(&bytes).contains(r#"current="2""#),
        "written as its position"
    );
    let read = omap::xml::read(bytes.as_slice()).expect("reads").map;

    assert_eq!(read.parts.position(read.parts.current()), Some(2));
}

#[test]
fn a_current_part_past_the_end_reads_as_the_first() {
    let mut map = empty_map();
    let _second = map.parts.add(MapPart::new("Second"));
    let mut bytes = Vec::new();
    omap::xml::write(&map, &mut bytes).expect("writes");
    let text = String::from_utf8(bytes)
        .expect("utf-8")
        .replace(r#"current="0""#, r#"current="7""#);

    let read = omap::xml::read(text.as_bytes()).expect("reads").map;

    assert_eq!(read.parts.current(), read.parts.first().id());
}

#[cfg(feature = "serde")]
#[test]
fn deserializing_parts_whose_current_part_is_missing_fails() {
    use omap::parts::MapParts;

    let mut map = empty_map();
    let second = map.parts.add(MapPart::new("Second"));
    map.parts.set_current(second).expect("a part here");
    let mut json = serde_json::to_value(&map.parts).expect("serializes");
    let first_only = serde_json::to_value(&empty_map().parts).expect("serializes");
    json["parts"] = first_only["parts"].clone();

    let error = serde_json::from_value::<MapParts>(json).expect_err("current is not a part");

    assert!(
        error.to_string().contains("current part"),
        "refused for its current part: {error}"
    );
}

#[test]
fn parts_after_an_unknown_element_are_read() {
    let mut map = empty_map();
    let _second = map.parts.add(MapPart::new("Second"));
    let mut bytes = Vec::new();
    omap::xml::write(&map, &mut bytes).expect("writes");
    let text = String::from_utf8(bytes).expect("utf-8");
    let first_part = text.find("<part ").expect("a part is written");
    let text = format!(
        "{}<unknown><child/></unknown>{}",
        &text[..first_part],
        &text[first_part..]
    );

    let read = omap::xml::read(text.as_bytes()).expect("reads").map;

    assert_eq!(read.parts.len(), 2);
}

/// The positions of the objects in `part`, in order.
fn xs_in(map: &Omap, part: MapPartId) -> Vec<f64> {
    map.objects
        .iter_in(part)
        .filter_map(|object| match object.value() {
            MapObject::Point(point) => Some(point.geometry.x()),
            _ => None,
        })
        .collect()
}

/// A map with `[2, 3]` in its first part and `[1, 4]` in another, added in the
/// order of the numbers.
fn interleaved() -> (Omap, MapPartId, MapPartId, Vec<ObjectId>) {
    let mut map = Omap::from_standard(Standard::Isom15000);
    let first = map.parts.first().id();
    let second = map.parts.add(MapPart::new("Second"));
    let ids = [(second, 1.), (first, 2.), (first, 3.), (second, 4.)]
        .map(|(part, x)| {
            map.add_object_to(part, PointObject::new(None, Point::new(x, 0.)))
                .expect("the part is in the map")
        })
        .to_vec();
    (map, first, second, ids)
}

#[test]
fn objects_that_change_part_keep_their_handles_and_places() {
    let (mut map, first, second, ids) = interleaved();
    map.move_objects([ids[3], ids[1]], first)
        .expect("all are in the map");
    assert_eq!(xs_in(&map, first), [2., 3., 4.]);
    map.move_object(ids[0], first).expect("both are in the map");
    assert_eq!(xs_in(&map, first), [1., 2., 3., 4.]);
    assert!(xs_in(&map, second).is_empty());
    assert!(ids.iter().all(|&id| map.objects.part_of(id) == Some(first)));

    let (mut map, first, second, _) = interleaved();
    map.merge_parts(first, second).expect("both are in the map");
    assert_eq!(xs_in(&map, first), [1., 2., 3., 4.]);

    let (mut map, first, _, ids) = interleaved();
    map.merge_all_parts(Some("All".to_owned()));
    assert_eq!(map.parts.first().name, "All");
    assert_eq!(xs_in(&map, first), [1., 2., 3., 4.]);
    assert!(ids.iter().all(|&id| map.objects.part_of(id) == Some(first)));
}

#[test]
fn nothing_moves_if_one_of_the_objects_is_gone() {
    let (mut map, first, second, ids) = interleaved();
    let _removed = map.objects.remove(ids[0]).expect("is in the map");
    assert!(matches!(
        map.move_objects([ids[3], ids[0]], first),
        Err(Error::NotFound)
    ));
    assert_eq!(xs_in(&map, second), [4.]);
}

#[test]
fn objects_are_changed_and_removed_by_part_symbol_and_handle() {
    let (mut map, first, second, ids) = interleaved();
    let symbol = map
        .symbol_set
        .iter_of::<PointSymbol>()
        .next()
        .expect("ISOM has a point symbol")
        .id();
    let set_x = |object: &mut MapObject, x: f64| {
        if let MapObject::Point(point) = object {
            point.geometry.set_x(x);
        }
    };

    for object in map.objects.values_mut_in(second) {
        set_x(object, 10.);
        if let MapObject::Point(point) = object {
            point.symbol = Some(symbol);
        }
    }
    assert_eq!(
        (xs_in(&map, first), xs_in(&map, second)),
        (vec![2., 3.], vec![10., 10.])
    );
    for object in map.objects.filter_mut(|object| object.id() == ids[1]) {
        set_x(object, 20.);
    }
    for object in map.objects.by_symbol_mut(symbol.into()).take(1) {
        set_x(object, 30.);
    }
    assert_eq!(
        (xs_in(&map, first), xs_in(&map, second)),
        (vec![20., 3.], vec![30., 10.])
    );

    assert_eq!(map.objects.by_symbol(symbol.into()).count(), 2);
    assert_eq!(map.objects.remove_by_symbol(symbol.into()).len(), 2);
    assert_eq!(
        (xs_in(&map, first), xs_in(&map, second)),
        (vec![20., 3.], vec![])
    );

    let object = PointObject::new(None, Point::new(0., 0.));
    assert!(map.objects.replace(ids[0], object).is_err(), "was removed");
    map.objects.clear();
    assert!(map.objects.is_empty() && !map.objects.contains(ids[1]));
}
