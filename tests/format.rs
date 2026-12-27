//! Choosing a file format by extension, and reading and writing through it.

#![cfg(feature = "xml")]

use std::io::ErrorKind;

use omap::format;

const ISOM_15000: &[u8] = include_bytes!("../src/default_maps/isom_15000.omap");

#[test]
fn formats_claim_their_extensions_in_any_case() {
    for (path, extensions) in [
        ("map.omap", &["omap", "xmap"][..]),
        ("dir/MAP.OMAP", &["omap", "xmap"]),
        ("map.Xmap", &["omap", "xmap"]),
        #[cfg(feature = "ocd")]
        ("dir/MAP.OCD", &["ocd"]),
        #[cfg(feature = "ocd")]
        ("map.Ocd", &["ocd"]),
    ] {
        let found = format::for_path(path).expect("a format claims it");
        assert_eq!(found.extensions(), extensions, "{path}");
    }
}

#[test]
fn no_format_claims_an_unknown_or_missing_extension() {
    for path in ["map.dwg", "map.json", "map", ""] {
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
    let path = std::env::temp_dir().join("omap-rs-unsupported-format-test.dwg");

    assert!(matches!(
        map.save(&path),
        Err(format::Error::UnsupportedExtension(extension)) if extension == "dwg"
    ));
    assert!(!path.exists(), "nothing is written");
    assert!(matches!(
        omap::Omap::open(&path),
        Err(format::Error::UnsupportedExtension(_))
    ));
}

#[test]
fn every_format_reads_what_it_wrote() {
    let map = omap::xml::read(ISOM_15000).expect("the bundled map reads");
    for format in format::all() {
        let mut written = Vec::new();
        format.write(&map, &mut written).expect("the map writes");
        let again = format
            .read(&mut written.as_slice())
            .expect("the written map reads")
            .map;
        // Some formats need more of them for the same.
        assert!(again.symbol_set.len() >= map.symbol_set.len());
        assert!(again.color_set.len() >= map.color_set.len());
    }
}

/// Whatever format a map is saved in, what it loses is reported.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
#[test]
fn saving_and_opening_report_what_is_lost() {
    use omap::objects::{BezierPath, LineObject};
    let mut map = omap::Omap::new(std::num::NonZeroU32::new(10_000).expect("not zero"));
    let part = map.parts.get_mut(0).expect("a map has a part");
    part.add_object(LineObject::new(None, BezierPath::empty()));
    let path = std::env::temp_dir().join(format!("omap-rs-warnings-{}.omap", std::process::id()));

    let warnings = map.save(&path).expect("saves");
    let reading = omap::Omap::open_with_warnings(&path).expect("opens");
    let written = std::fs::read_to_string(&path).expect("is there");
    std::fs::remove_file(path).expect("is removed");

    assert!(written.contains(r#"<objects count="0">"#), "{written}");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].to_string().contains("without geometry"));
    assert_eq!(reading.warnings, []);
    assert_eq!(reading.map.iter_all_objects().count(), 0);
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
    let map = omap::xml::read(ISOM_15000).expect("the bundled map reads");

    for format in format::all() {
        let read = format.read(&mut BrokenDisk);
        assert!(
            matches!(&read, Err(format::Error::Io(error)) if error.kind() == ErrorKind::PermissionDenied),
            "{:?}: {:?}",
            format.extensions(),
            read.err()
        );
        let written = format.write(&map, &mut BrokenDisk);
        assert!(
            matches!(&written, Err(format::Error::Io(error)) if error.kind() == ErrorKind::StorageFull),
            "{:?}: {written:?}",
            format.extensions()
        );
    }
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
