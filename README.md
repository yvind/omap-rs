# Omap-rs
[![crates.io version](https://img.shields.io/crates/v/omap.svg)](https://crates.io/crates/omap)
[![docs.rs docs](https://docs.rs/omap/badge.svg)](https://docs.rs/omap)  

A library for orienteering maps. It reads and writes the files of OpenOrienteering Mapper (`.omap`) and OCAD (`.ocd`).

```toml
[dependencies]
omap = { version = "0.14", features = ["geo_ref"] }
```

Four features are off by default: `geo_ref` calculates georeferencing and converts between projections, `ocd` reads and writes OCAD files, `rsmap` reads and writes a map as lines of JSON, and `serde` makes a map serializable. The `xml` feature is on by default, see [File formats](#file-formats).

For writing new files you can either start with a completely empty map `Omap::new` or with the complete symbol set and color order of a bundled standard: `Omap::from_standard(Standard::Isom15000)`, `Standard::Isom10000` or `Standard::Issprom4000`. With the `geo_ref`-feature, `Omap::from_standard_georeferenced` also georeferences it.

Coordinates are in mm of paper, with `x` to the right and `y` up, towards magnetic north.

Or you can start from an already existing file with `Omap::open`, and write with `Omap::save`.

## File formats
`Omap` is the map's domain model; a file format is one way to store it. `Omap::open` and `Omap::save` choose the format by the file's extension through `omap::format`, and `omap::format::all()` lists every format compiled in, for an application's open and save dialogs. The OpenOrienteering Mapper XML format (`.omap` and `.xmap`) is `omap::xml`, whose `read` and `write` also work on any reader or writer. It is the default `xml` feature; an application that only uses the domain model, or only serde, can turn it off, which also removes the bundled standard maps.

The OCAD format (`.ocd`, versions 12 and 2018) is `omap::ocd`, behind the `ocd` feature, which is off by default. OCAD and the map model each describe things the other cannot, so `ocd::read` and `ocd::write` never fail on such a feature: they skip or approximate it and return a list of warnings beside the result. `xml::write` returns warnings too, for what Mapper lacks, as does `Omap::save` for either format. `Omap::open_with_warnings` gives those of reading.

The `rsmap` feature, off by default, adds `omap::rsmap` (`.rsmap`), which belongs to no program and holds everything an `Omap` does but its view and which part is current. Each color, symbol, part, template and object is a line of JSON with an id that stays the same, so a change to one object changes one line, and version control can show it and merge it with others. `rsmap::read` warns of what does not fit together after a merge, such as an object that is there twice. Read a file with a later version of the crate, not an earlier one.

## Geo-referencing
With the `geo_ref`-feature automatic geo-referencing with magnetic north and scale factor calculation is enabled and done with the `omap::geo_referencing::GeoRef::initialize` function. \
It is not enabled by default because of the extra dependencies needed (`proj-core` and `proj-wkt` for coordinate projections, `world_magnetic_model` for the calculation of magnetic north and `chrono` for the date to calculate it for, as magnetic north changes over time; the model covers 2020 to 2029). Without this feature the georeferencing must be done by hand.

**NB!** if you change any field (or the entire thing) in the map's `geo_referencing`-field then all the map objects projected/geographic positions will change as their coordinates are given in mm-of-paper and remain untouched.
The best practice is to set the map's geo referencing before adding any objects.

`omap::geo_referencing::MapTransform` goes back and forth between mm-of-paper and projected coordinates given by the map's georeferencing, with `to_projected` and `to_map`. Obtain one by calling `create_transform` on the map's `geo_referencing` field. Both take anything that is `omap::Transformable`: a `Coord`, `Point`, `LineString`, `Polygon`, `BezierPath` and the like, or a whole object.

`Omap::reproject` changes the map's georeferencing and keeps objects and non-georeferenced templates at the same real-world positions. Without `geo_ref`, both georeferencings must use the same projection; with `geo_ref`, differing projections are converted automatically.

With the `geo_ref`-feature the same `MapTransform` also reaches WGS84 (`x` longitude, `y` latitude, in degrees) without a second projection dependency: `to_wgs84` goes from mm-of-paper all the way to degrees, and `from_wgs84` comes back, for the same geometries.
They chain the paper ↔ projected step with a projection between the map's CRS and WGS84, resolved through `CrsType::to_crs_def`, the same resolution `GeoRef::initialize` uses.
That projection is compiled by `create_transform`, so hold on to the transform instead of calling `create_transform` per object.

## Reading and writing

Reading a map and writing it again keeps everything Mapper put in the file, except the undo history and the print settings. Numbers and codes may be written differently, such as `0.35` for `0.350` and `101` for `101.0`. Settings without any effect are left out, such as the fill pattern of a line object. Paths of a single point are left out. A line of several paths, which Mapper makes of an area with holes, becomes a line for each. A section that cannot be read is an error, but most single values in the templates or the view get their default instead.

To also test this with your own maps, set `OMAP_TEST_MAPS` to a folder of `.omap` and `.ocd` files and run `cargo test --all-features --test round_trip --test ocd_records`.

## Undo and copying between maps

Cloning an `Omap` is cheap, as clones share their contents until changed. To
undo, keep a clone and go back to it. A handle to something added after the
clone was taken then resolves to nothing, even once something else is added.

A handle only works in the map it came from and in clones of it.
`Omap::import_symbols` and `Omap::import_objects` copy symbols and objects from
another map together with the colors and symbols they use, and reuse the ones
the map already has.

## Dash-points and beziers

Line and area objects store their exact mixed straight/cubic geometry as a `BezierPath` or a `BezierPolygon`. A line can end where it started without being closed: `BezierPath::is_closed` tells. Every vertex has `VertexMarks`, which tell corner points and dash points apart, including both endpoints of an open path, and this geometry
is always used when writing.

Use `BezierPath::fit_line_string(line_string, error)` or
`BezierPolygon::fit_polygon(polygon, error)` to fit smooth cubic geometry
without depending directly on `linestring2bezier`:

```rust
use omap::geo_types::{LineString, Polygon};
use omap::objects::{AreaObject, BezierPath, BezierPolygon, LineObject};

fn fit(line_string: LineString, polygon: Polygon) -> omap::Result<(LineObject, AreaObject)> {
    let error = omap::NonNegativeF64::clamped_from(0.1);
    let line = LineObject::new(None, BezierPath::fit_line_string(line_string, error)?);
    let area = AreaObject::new(None, BezierPolygon::fit_polygon(polygon, error)?);
    Ok((line, area))
}
```

Passing a `LineString` or `Polygon` directly to `LineObject::new` or
`AreaObject::new` instead preserves the input as straight segments.

`flatten(error)` on a geometry replaces its curves by straight segments, and
keeps the marks of its vertices. `BezierPath::to_line_string` and
`BezierPolygon::to_polygon` give the `geo_types` geometry instead.

Empty line and area geometries can remain in a map while they are being
edited, but they are omitted when an `.omap` file is written. Consequently,
writing and reading a map removes empty line and area objects.

## Example

This needs the `geo_ref`- and `xml`-features.

```rust,no_run
use geo_types::{Coord, LineString};
use omap::{
    Code, Omap, Standard,
    colors::Color,
    geo_referencing::CrsType,
    objects::LineObject,
    symbols::LinePathSymbolId,
};

fn main() -> omap::Result<()> {
    let proj_center = Coord {
        x: 463_575.5,
        y: 6_833_849.6,
    };
    let map_center_elevation_meters = 2_469.;
    let crs_epsg_code = 25832;

    let mut map = Omap::from_standard_georeferenced(
        Standard::Isom15000,
        proj_center,
        CrsType::Epsg(crs_epsg_code),
        map_center_elevation_meters,
        omap::chrono::Local::now().date_naive(),
    )
    .expect("the default map initializes at the given projected center");

    // Iterate through the colors, in priority order
    for color in map.color_set.values() {
        match color {
            // Colors are split between `SpotColor` which defines new colors
            Color::Spot(spot) => {
                println!("{} with spot name {}", spot.name, spot.spotcolor_name);
            }
            // Or `MixedColor` which are made up of weighted `SpotColor`-components
            Color::Mixed(mixed) => println!("{}", mixed.name),
        }
    }

    // The symbol set owns the symbols and hands out `SymbolId` handles. A handle
    // is a `Copy` integer that keeps naming the same symbol across sorting, and
    // stops resolving once the symbol is removed.
    let erosion_gully = map
        .symbol_set
        .find_by_code(Code::new(107, 0, 0))
        .expect("the default symbol set contains erosion gully");

    // O-mapper makes no difference between line objects and area objects, but we do.
    let mut ls = LineObject::new(
        erosion_gully.narrow::<LinePathSymbolId>(),
        // LineStrings become straight Bézier segments. Geometry
        // coordinates are always in mm of paper.
        LineString::new(vec![Coord { x: 0., y: 0. }, Coord { x: 200., y: 100. }]),
    );
    // Add some tags to the object
    ls.tags.insert("Some Key".to_string(), "My value".to_string());

    // A map can have multiple parts.
    // This adds to the current one, and `add_object_to` to any.
    map.add_object(ls);

    // O-mapper makes no difference between combined line symbols and combined area symbols, but we do
    // This will debug-print a `CombinedLineSymbol`
    if let Some(s) = map
        .symbol_set
        .find_by_name("Railway, Olive background")
    {
        dbg!(s);
    }

    map.save("./test_write.omap")?;
    Ok(())
}
```
