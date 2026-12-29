//! Object handles stay valid when objects move between parts.

#![cfg(feature = "xml")]

use geo_types::{LineString, Point};
use omap::objects::{LineObject, MapObject, ObjectId, ObjectKind, PointObject};
use omap::parts::{MapPart, MapPartId};
use omap::{Error, Omap, Standard};

fn point(x: f64) -> PointObject {
    PointObject::new(None, Point::new(x, 0.))
}

/// A map with two parts, each holding one point object.
fn two_parts() -> (Omap, [MapPartId; 2], [ObjectId; 2]) {
    let mut map = Omap::from_standard(Standard::Isom15000);
    let a = map.parts.first().id();
    let b = map.parts.add(MapPart::new("Second"));
    let in_a = map
        .add_object_to(a, point(1.))
        .expect("the part is in the map");
    let in_b = map
        .add_object_to(b, point(2.))
        .expect("the part is in the map");
    (map, [a, b], [in_a, in_b])
}

fn x(map: &Omap, id: ObjectId) -> Option<f64> {
    match map.objects.get(id)? {
        MapObject::Point(point) => Some(point.geometry.x()),
        _ => None,
    }
}

#[test]
fn moving_or_asking_after_a_removed_object_does_nothing() {
    let (mut map, [_, b], [in_a, _]) = two_parts();
    let _removed = map.objects.remove(in_a).expect("resolves");

    assert!(matches!(map.move_object(in_a, b), Err(Error::NotFound)));
    assert_eq!(map.objects.part_of(in_a), None);
    assert!(map.objects.remove(in_a).is_none());
}

#[test]
fn nothing_is_added_to_a_part_not_in_the_map() {
    let (mut map, [_, b], _) = two_parts();
    let _removed = map.remove_part(b).expect("not the last part");

    let error = map.add_object_to(b, point(3.)).expect_err("b was removed");

    assert!(matches!(error, Error::NotFound));
    assert_eq!(map.objects.len(), 1, "nothing was added");
}

#[test]
fn handles_from_another_map_name_nothing_in_this_one() {
    let (mut map, _, [in_a, _]) = two_parts();
    let (other, [other_first, _], [other_object, _]) = two_parts();

    let error = map
        .add_object_to(other_first, point(3.))
        .expect_err("the part is in the other map");
    assert!(matches!(error, Error::NotFound));
    assert!(matches!(
        map.move_object(in_a, other_first),
        Err(Error::NotFound)
    ));
    assert_eq!(x(&map, other_object), None);
    assert_eq!(x(&other, other_object), Some(1.));
}

#[test]
fn a_part_brought_back_by_a_snapshot_brings_its_objects_handles() {
    let (mut map, [_, b], [_, in_b]) = two_parts();
    let snapshot = map.clone();

    let _removed = map.remove_part(b).expect("not the last part");
    assert_eq!(x(&map, in_b), None);
    map = snapshot;

    assert_eq!(x(&map, in_b), Some(2.));
    assert_eq!(map.objects.part_of(in_b), Some(b));
}

#[test]
fn a_handle_follows_its_object_through_a_change_of_kind() {
    let (mut map, [a, _], [in_a, _]) = two_parts();

    let old = map
        .objects
        .replace(in_a, LineObject::new(None, LineString::new(Vec::new())))
        .expect("was added");

    assert_eq!(old.kind(), ObjectKind::Point);
    assert_eq!(
        map.objects.get(in_a).map(MapObject::kind),
        Some(ObjectKind::Line)
    );
    assert_eq!(map.objects.part_of(in_a), Some(a), "in the same part");
}

#[cfg(feature = "serde")]
#[test]
fn handles_resolve_after_a_serde_round_trip() {
    let (map, [a, b], [in_a, in_b]) = two_parts();

    let json = serde_json::to_string(&map).expect("serializes");
    let mut read: Omap = serde_json::from_str(&json).expect("deserializes");

    assert_eq!(x(&read, in_a), Some(1.));
    assert_eq!(x(&read, in_b), Some(2.));
    assert_eq!(read.objects.part_of(in_a), Some(a));
    assert_eq!(read.objects.part_of(in_b), Some(b));

    let added = read
        .add_object_to(a, point(5.))
        .expect("the part is in the map");
    assert!(added != in_a && added != in_b, "no handle is issued twice");

    let mut later = serde_json::to_value(&map).expect("serializes");
    later["objects"]["items"][1][0]["sequence"] = 1_000_000.into();
    let mut read: Omap = serde_json::from_value(later).expect("deserializes");
    let added = read.add_object(point(5.));
    let last = read.objects.iter().next_back().expect("has objects");
    assert_eq!(last.id(), added, "a new object goes last");
}
