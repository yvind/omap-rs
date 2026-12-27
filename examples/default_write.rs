#![cfg_attr(
    not(all(target_family = "wasm", target_os = "unknown")),
    expect(
        clippy::print_stdout,
        reason = "the example intentionally displays the map data it reads"
    )
)]
#![cfg_attr(
    not(all(target_family = "wasm", target_os = "unknown")),
    expect(
        clippy::expect_used,
        reason = "the bundled default map contains the required symbol and map part"
    )
)]
#![cfg_attr(
    all(target_family = "wasm", target_os = "unknown"),
    allow(unused_imports)
)]

use geo_types::{Coord, LineString};
#[cfg(feature = "geo_ref")]
use omap::geo_referencing::CrsType;
use omap::{
    Code, Omap, Standard,
    colors::Color,
    objects::LineObject,
    symbols::{Component, Symbol},
};

/// The example reads and saves files, which wasm32-unknown-unknown cannot.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
fn main() {}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn main() -> omap::Result<()> {
    #[cfg(feature = "geo_ref")]
    let mut map = {
        let proj_center = Coord {
            x: 463_575.5,
            y: 6_833_849.6,
        };
        let map_center_elevation_meters = 2_469.;
        let crs_epsg_code = 25832;
        Omap::from_standard_georeferenced(
            Standard::Isom15000,
            proj_center,
            CrsType::Epsg(crs_epsg_code),
            map_center_elevation_meters,
            chrono::Local::now().date_naive(),
        )?
    };
    #[cfg(not(feature = "geo_ref"))]
    let mut map = Omap::from_standard(Standard::Isom15000);

    for color in map.color_set.values() {
        match color {
            Color::Spot(spot) => {
                println!("{} with spot name {}", spot.name, spot.spotcolor_name);
            }
            Color::Mixed(mixed) => println!("{}", mixed.name),
        }
    }

    let erosion_gully = map
        .symbol_set
        .find_by_code(Code::new(107, 0, 0))
        .and_then(|symbol| symbol.as_line_path())
        .expect("the default map contains erosion gully as a line symbol (107)");

    let mut ls = LineObject::new(
        Some(erosion_gully),
        // geometry coordinates are always in mm of paper
        LineString::new(vec![Coord { x: 0., y: 0. }, Coord { x: 200., y: 100. }]),
    );
    ls.metadata
        .tags
        .insert("Some Key".to_owned(), "My value".to_owned());

    map.parts
        .get_mut(0)
        .expect("the default map has a first part")
        .add_object(ls);

    println!("\nCombined Line symbols:");
    for symbol in map.symbol_set.values() {
        if let Symbol::CombinedLine(s) = symbol {
            println!("{}", s.common.name);
        }
    }
    if let Some(s) = map.symbol_set.find_by_name("Railway, Olive background") {
        println!("{:?}", s.symbol());
    }

    let mut num = 0;
    for symbol in map.symbol_set.values() {
        if let Symbol::Line(ls) = symbol {
            if let Some(_ss_) = &ls.start_symbol {
                num += 1;
            }
            if let Some(_ms_) = &ls.mid_symbol {
                num += 1;
            }
            if let Some(_ds_) = &ls.dash_symbol {
                num += 1;
            }
            if let Some(_es_) = &ls.end_symbol {
                num += 1;
            }
        }
        if let Symbol::CombinedLine(s) = symbol {
            for component in s.components() {
                if let Component::Private(ls) = component {
                    if let Some(_ss_) = &ls.start_symbol {
                        num += 1;
                    }
                    if let Some(_ms_) = &ls.mid_symbol {
                        num += 1;
                    }
                    if let Some(_ds_) = &ls.dash_symbol {
                        num += 1;
                    }
                    if let Some(_es_) = &ls.end_symbol {
                        num += 1;
                    }
                }
            }
        }
    }
    println!("\nNumber of sub symbols in line symbols: {num}");

    println!("Does the map pass validation: {:?}", map.validate());

    map.save("./test_write.omap")?;
    Ok(())
}
