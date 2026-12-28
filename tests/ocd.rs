//! Reading and writing the OCAD format.

#![cfg(feature = "ocd")]

#[path = "common/handles.rs"]
mod handles;

use handles::by_place;
use omap::ocd;

/// A bare 60-byte OCAD file header of `version`, with no index blocks.
fn header(version: u16) -> Vec<u8> {
    let mut bytes = vec![0; 60];
    bytes[0..2].copy_from_slice(&0x0cad_u16.to_le_bytes());
    bytes[4..6].copy_from_slice(&version.to_le_bytes());
    bytes
}

#[test]
fn versions_12_and_2018_are_read() {
    for version in [12, 2018] {
        assert!(
            ocd::read(header(version).as_slice()).is_ok(),
            "version {version}"
        );
    }
}

#[test]
fn other_versions_are_rejected_by_number() {
    for version in [6, 8, 9, 10, 11, 13, 2019, 2020] {
        assert!(
            matches!(
                ocd::read(header(version).as_slice()),
                Err(ocd::Error::UnsupportedVersion(found)) if found == version
            ),
            "version {version}"
        );
    }
}

#[test]
fn course_setting_projects_and_server_files_are_not_maps() {
    for file_type in [1, 8] {
        let mut bytes = header(12);
        bytes[2] = file_type;
        assert!(
            matches!(
                ocd::read(bytes.as_slice()),
                Err(ocd::Error::NotAMap(found)) if found == file_type
            ),
            "file type {file_type}"
        );
    }
}

#[test]
fn a_file_without_the_ocad_mark_is_not_ocad() {
    let mut bytes = header(12);
    bytes[0] = 0;
    assert!(matches!(
        ocd::read(bytes.as_slice()),
        Err(ocd::Error::NotOcad)
    ));
    assert!(matches!(
        ocd::read(b"<?xml version=\"1.0\"?>".as_slice()),
        Err(ocd::Error::NotOcad)
    ));
}

#[cfg(feature = "xml")]
const BUNDLED: [(&str, &[u8]); 4] = [
    (
        "isom_15000",
        include_bytes!("../src/default_maps/isom_15000.omap"),
    ),
    (
        "isom_10000",
        include_bytes!("../src/default_maps/isom_10000.omap"),
    ),
    (
        "issprom_4000",
        include_bytes!("../src/default_maps/issprom_4000.omap"),
    ),
    (
        "from_path",
        include_bytes!("../example_data/from_path.omap"),
    ),
];

/// `map` written as OCAD, then read back.
#[cfg(feature = "xml")]
fn through_ocad(map: &omap::Omap) -> omap::Omap {
    let mut written = Vec::new();
    ocd::write(map, &mut written).expect("the map writes as OCAD");
    ocd::read(written.as_slice())
        .expect("the written map reads")
        .map
}

#[cfg(feature = "xml")]
#[test]
fn a_map_through_ocad_once_comes_through_again_unchanged() {
    for (name, bytes) in BUNDLED {
        let map = omap::xml::read(bytes).expect("the bundled map reads");
        let once = through_ocad(&map);
        assert!(once.validate().is_ok(), "{name}");
        assert!(once.color_set.len() >= map.color_set.len(), "{name}");
        let twice = through_ocad(&once);
        assert!(
            by_place(&twice, &twice) == by_place(&once, &once),
            "{name}: the second pass through OCAD changed the map"
        );
    }
}

const FROM_PATH: &[u8] = include_bytes!("../example_data/from_path.ocd");

/// Cut anywhere, the file is refused or what is missing is reported.
#[test]
fn a_file_that_is_cut_short_is_never_read_as_whole() {
    let whole = ocd::read(FROM_PATH).expect("reads").map;
    let whole = by_place(&whole, &whole);
    for cut in (0..FROM_PATH.len()).step_by(499) {
        if let Ok(reading) = ocd::read(&FROM_PATH[..cut]) {
            assert!(
                !reading.warnings.is_empty() || by_place(&reading.map, &reading.map) == whole,
                "cut at {cut}"
            );
        }
    }
}

/// Every object index entry names the same object, so a small file would hold a
/// huge map.
#[test]
fn records_that_share_their_bytes_are_refused() {
    const COORDS: u32 = 10_000;
    let mut bytes = header(12);
    let block = 64_u32;
    bytes[12..16].copy_from_slice(&block.to_le_bytes());
    let object = block + 4 + 256 * 40;
    bytes.resize(object as usize, 0);
    for entry in 0..256 {
        let at = block as usize + 4 + entry * 40;
        bytes[at + 16..at + 20].copy_from_slice(&object.to_le_bytes());
        bytes[at + 24..at + 28].copy_from_slice(&(-1_i32).to_le_bytes());
        bytes[at + 28] = 2;
        bytes[at + 30] = 1;
    }
    let mut record = [0; 56];
    record[44..48].copy_from_slice(&COORDS.to_le_bytes());
    bytes.extend(record);
    bytes.resize(bytes.len() + 8 * COORDS as usize, 0);

    assert!(matches!(
        ocd::read(bytes.as_slice()),
        Err(ocd::Error::OverlappingRecords)
    ));
}

/// Every object has a copy of its layer's name, so a small file with a long one
/// would hold a huge map.
#[test]
fn a_long_layer_name_on_many_objects_is_refused() {
    use omap::objects::PointObject;
    let mut map = omap::Omap::new(std::num::NonZeroU32::new(10_000).expect("not zero"));
    let part = map.parts.get_mut(0).expect("a map has a part");
    for _ in 0..1000 {
        let mut point = PointObject::new(None, geo_types::Point::new(0., 0.));
        let tag = ("OCAD_import_layer".to_owned(), "layer".repeat(10_000));
        point.tags.extend([tag]);
        part.add_object(point);
    }
    let mut written = Vec::new();
    let _warnings = ocd::write(&map, &mut written).expect("writes");
    assert!(matches!(
        ocd::read(written.as_slice()),
        Err(ocd::Error::OverlappingRecords)
    ));
}
