//! Reprojecting keeps objects in place on the ground; assigning a new
//! georeferencing keeps them in place on paper.

use std::num::NonZeroU32;

use geo_types::{Coord, Point};
use omap::Omap;
use omap::geo_referencing::GeoRef;
use omap::objects::{MapObject, PointObject};

const SCALE: NonZeroU32 = NonZeroU32::new(10_000).expect("nonzero");

/// A map with one point object at `(10, 20)` mm on paper.
fn map() -> Omap {
    let mut map = Omap::new(SCALE);
    map.geo_referencing.projected_ref_point = Coord {
        x: 500_000.,
        y: 6_000_000.,
    };
    map.parts
        .get_mut(0)
        .expect("a new map has a part")
        .add_object(PointObject::new(None, Point::new(10., 20.)));
    map
}

fn on_paper(map: &Omap) -> Coord {
    match map
        .iter_all_objects()
        .next()
        .expect("the map holds an object")
    {
        MapObject::Point(point) => point.geometry.0,
        _ => unreachable!("the map holds a point"),
    }
}

fn on_ground(map: &Omap) -> Coord {
    map.geo_referencing
        .create_transform()
        .to_projected(on_paper(map))
}

fn moved(georef: &GeoRef) -> GeoRef {
    let mut moved = georef.clone();
    moved.projected_ref_point.x += 250.;
    moved.projected_ref_point.y -= 100.;
    moved
}

fn close(a: Coord, b: Coord) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

#[test]
fn reproject_keeps_objects_on_the_ground() {
    let mut map = map();
    let ground = on_ground(&map);
    let new = moved(&map.geo_referencing);

    map.reproject(new.clone()).expect("same CRS");

    assert_eq!(
        map.geo_referencing.projected_ref_point,
        new.projected_ref_point
    );
    assert!(close(on_ground(&map), ground));
    assert!(!close(on_paper(&map), Coord { x: 10., y: 20. }));
}

#[test]
fn assigning_a_georeferencing_keeps_objects_on_paper() {
    let mut map = map();
    let ground = on_ground(&map);

    map.geo_referencing = moved(&map.geo_referencing);

    assert_eq!(on_paper(&map), Coord { x: 10., y: 20. });
    assert!(!close(on_ground(&map), ground));
}

#[cfg(not(feature = "geo_ref"))]
#[test]
fn reprojecting_to_another_crs_needs_geo_ref_and_changes_nothing() {
    let mut map = map();
    let before = map.geo_referencing.clone();
    let mut other = moved(&before);
    other.crs_type = omap::geo_referencing::CrsType::Epsg(25832);

    let result = map.reproject(other);

    assert!(matches!(
        result,
        Err(omap::Error::CannotGetTransformBetweenDifferentGeoRef)
    ));
    assert_eq!(
        map.geo_referencing.projected_ref_point,
        before.projected_ref_point
    );
    assert_eq!(map.geo_referencing.crs_type, before.crs_type);
    assert_eq!(on_paper(&map), Coord { x: 10., y: 20. });
}
