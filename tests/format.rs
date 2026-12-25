//! Choosing a file format by extension, and reading and writing through it.

#![cfg(feature = "xml")]

use std::io::ErrorKind;

use omap::format;

const ISOM_15000: &[u8] = include_bytes!("../src/default_maps/isom_15000.omap");

#[test]
fn the_xml_format_claims_omap_and_xmap_in_any_case() {
    for path in ["map.omap", "map.xmap", "dir/MAP.OMAP", "map.Xmap"] {
        let found = format::for_path(path).expect("a format claims it");
        assert!(found.extensions().contains(&"omap"), "{path}");
    }
}

#[test]
fn no_format_claims_an_unknown_or_missing_extension() {
    for path in ["map.ocd", "map.json", "map", ""] {
        assert!(format::for_path(path).is_none(), "{path}");
    }
}

#[test]
fn every_format_listed_is_one_for_path_finds() {
    assert!(!format::all().is_empty());
    for listed in format::all() {
        for extension in listed.extensions() {
            assert!(format::for_path(format!("map.{extension}")).is_some());
        }
    }
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
#[test]
fn an_unsupported_extension_is_reported_before_touching_the_disk() {
    let map = omap::xml::read(ISOM_15000).expect("the bundled map reads");
    let path = std::env::temp_dir().join("omap-rs-unsupported-format-test.ocd");

    assert!(matches!(
        map.save(&path),
        Err(format::Error::UnsupportedExtension(extension)) if extension == "ocd"
    ));
    assert!(!path.exists(), "nothing is written");
    assert!(matches!(
        omap::Omap::open(&path),
        Err(format::Error::UnsupportedExtension(_))
    ));
}

#[test]
fn a_format_reads_what_it_wrote() {
    let format = format::for_path("map.omap").expect("the xml format");
    let map = format
        .read(&mut { ISOM_15000 })
        .expect("the bundled map reads");

    let mut written = Vec::new();
    format.write(&map, &mut written).expect("the map writes");
    let again = format
        .read(&mut written.as_slice())
        .expect("the written map reads");

    assert_eq!(again.symbol_set.len(), map.symbol_set.len());
    assert_eq!(again.color_set.len(), map.color_set.len());
}

/// Fails every read and write, as a disk does when it is full or unreadable.
struct BrokenDisk;

impl std::io::Read for BrokenDisk {
    fn read(&mut self, _buffer: &mut [u8]) -> std::io::Result<usize> {
        Err(ErrorKind::PermissionDenied.into())
    }
}

impl std::io::Write for BrokenDisk {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(ErrorKind::StorageFull.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_failing_reader_or_writer_is_an_io_error() {
    let format = format::for_path("map.omap").expect("the xml format");
    let map = format
        .read(&mut { ISOM_15000 })
        .expect("the bundled map reads");

    let read = format.read(&mut BrokenDisk);
    assert!(
        matches!(&read, Err(format::Error::Io(error)) if error.kind() == ErrorKind::PermissionDenied),
        "{:?}",
        read.err()
    );
    let written = format.write(&map, &mut BrokenDisk);
    assert!(
        matches!(&written, Err(format::Error::Io(error)) if error.kind() == ErrorKind::StorageFull),
        "{written:?}"
    );
}

/// So `?` takes both in a function that opens a map and changes it.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
#[test]
fn a_format_error_converts_to_the_crate_error() {
    fn open() -> omap::Result<omap::Omap> {
        Ok(omap::Omap::open("map.unknown")?)
    }

    assert!(matches!(
        open(),
        Err(omap::Error::Format(error))
            if matches!(*error, format::Error::UnsupportedExtension(_))
    ));
}

#[test]
fn a_malformed_file_is_a_format_error() {
    let format = format::for_path("map.omap").expect("the xml format");
    assert!(matches!(
        format.read(&mut b"<map".as_slice()),
        Err(format::Error::Xml(_))
    ));
}
