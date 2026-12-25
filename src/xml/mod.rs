//! Reading and writing the `OpenOrienteering` Mapper XML format (`.omap`,
//! `.xmap`).
//!
//! The domain types know nothing of the format: everything about how a map is
//! laid out as XML, including how handles become the format's integer
//! indices, lives here.

mod colors;
mod defaults;
mod error;
mod format_info;
mod georef;
mod losses;
mod objects;
mod parts;
mod reader;
mod symbols;
mod templates;
mod text;
mod units;
mod view;

pub use defaults::Standard;
pub use error::{CoordinateComponent, Error, Result};
pub(in crate::xml) use text::write_notes;

use std::io::{BufReader, Read, Write};

use quick_xml::{
    Writer,
    events::{BytesEnd, BytesStart, Event},
};

use crate::{
    Omap, colors::ColorSet, format, geo_referencing::GeoRef, parts::MapParts, symbols::SymbolSet,
    templates::Templates, view::View,
};
use format::{Reading, Warning};
use format_info::{OmapVersion, XmlDeclaration};
use reader::XmlReader;

/// The `OpenOrienteering` Mapper XML format: `.omap` and `.xmap` files.
#[derive(Debug, Clone, Copy, Default)]
pub struct Xml;

impl format::Format for Xml {
    fn extensions(&self) -> &'static [&'static str] {
        &["omap", "xmap"]
    }

    fn read(&self, reader: &mut dyn Read) -> Result<Reading, format::Error> {
        Ok(Reading {
            map: read(reader)?,
            warnings: Vec::new(),
        })
    }

    fn write(&self, map: &Omap, writer: &mut dyn Write) -> Result<Vec<Warning>, format::Error> {
        Ok(write(map, writer)?)
    }
}

/// Reads a map in the `OpenOrienteering` Mapper XML format.
///
/// The `undo`, `redo` and `print` sections of the file are ignored. So is a
/// path of a single point, and a line or area object without any other, and the
/// mark for gaps in a path, which Mapper only uses while it draws. Most
/// values of colors, templates and the view that cannot be read get their
/// default, and an object without a readable symbol has none.
/// Everything else is kept when written.
///
/// The sections `georeferencing`, `colors`, `symbols` and `parts` are required.
/// `notes`, `templates` and `view` can be left out.
///
/// # Errors
///
/// Returns an error if a required section is missing, any section cannot be
/// parsed, or the file ends too early.
pub fn read(reader: impl Read) -> Result<Omap> {
    let (mut reader, root) = XmlReader::open(BufReader::new(reader))?;
    OmapVersion::parse(&root)?;

    let mut georef = None;
    let mut colors = None;
    let mut symbols = None;
    let mut parts = None;

    let mut notes = String::new();
    let mut templates = Templates::default();
    let mut view = View::default();

    reader.children("map", |reader, name, element| {
        match name {
            "notes" => notes = reader.text()?,
            "georeferencing" => georef = Some(GeoRef::parse(reader, element)?),
            "colors" => colors = Some(ColorSet::parse(reader)?),
            "symbols" => {
                let (_, colors) = colors.as_ref().ok_or(Error::MissingElement("colors"))?;
                symbols = Some(SymbolSet::parse(reader, element, colors)?);
            }
            "parts" => {
                let symbols = symbols.as_ref().ok_or(Error::MissingElement("symbols"))?;
                parts = Some(MapParts::parse(reader, symbols)?);
            }
            "templates" => templates = Templates::parse(reader, element)?,
            "view" => view = View::parse(reader, element, &mut templates)?,
            _ => (),
        }
        Ok(())
    })?;

    Ok(Omap {
        notes,
        geo_referencing: georef.ok_or(Error::MissingElement("georeferencing"))?,
        color_set: colors.ok_or(Error::MissingElement("colors"))?.0,
        symbol_set: symbols.ok_or(Error::MissingElement("symbols"))?,
        parts: parts.ok_or(Error::MissingElement("parts"))?,
        templates,
        view,
    })
}

/// Writes `map` in the `OpenOrienteering` Mapper XML format, and returns what
/// Mapper could not hold of it.
///
/// Symbols are written in the order the symbol set holds them. Call
/// [`crate::symbols::SymbolSet::sort`] first to write them by
/// [`crate::Code`].
///
/// # Errors
///
/// Returns an error if any of the map data cannot be serialized.
pub fn write(map: &Omap, writer: impl Write) -> Result<Vec<Warning>> {
    let mut writer = Writer::new(writer);

    XmlDeclaration::write(&mut writer)?;
    writer.get_mut().write_all(b"\n".as_slice())?;
    OmapVersion::write(&mut writer)?;
    writer.get_mut().write_all(b"\n".as_slice())?;

    write_notes(map.notes.as_str(), &mut writer)?;
    writer.get_mut().write_all(b"\n".as_slice())?;

    map.geo_referencing.write(&mut writer)?;
    writer.get_mut().write_all(b"\n".as_slice())?;

    // write colors
    map.color_set.write(&mut writer)?;
    writer.get_mut().write_all(b"\n".as_slice())?;
    // Keeps versions of Mapper before 0.6 from reading what they cannot.
    writer.write_event(Event::Start(
        BytesStart::new("barrier").with_attributes([("version", "6"), ("required", "0.6.0")]),
    ))?;
    writer.get_mut().write_all(b"\n".as_slice())?;
    map.symbol_set.write(&mut writer, &map.color_set)?;
    writer.get_mut().write_all(b"\n".as_slice())?;
    // write objects
    map.parts.write(&mut writer, &map.symbol_set)?;
    writer.get_mut().write_all(b"\n".as_slice())?;
    // write templates
    let vis = map.templates.write(&mut writer)?;
    writer.get_mut().write_all(b"\n".as_slice())?;
    // write view
    map.view.write(&mut writer, vis)?;
    writer.get_mut().write_all(b"\n".as_slice())?;
    writer.write_event(Event::End(BytesEnd::new("barrier")))?;
    writer.get_mut().write_all(b"\n".as_slice())?;
    writer.write_event(Event::End(BytesEnd::new("map")))?;
    writer.get_mut().flush()?;
    Ok(losses::of(map))
}

#[cfg(all(test, not(all(target_family = "wasm", target_os = "unknown"))))]
mod file_tests {
    use std::{fs, num::NonZeroU32, path::Path};

    use geo_types::Point;

    use crate::{Error, Omap, Standard, objects::PointObject};

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn save_preserves_existing_file_when_serialization_fails() -> TestResult {
        let path = std::env::temp_dir().join(format!(
            "omap-rs-atomic-write-test-{}.omap",
            std::process::id(),
        ));
        fs::write(&path, b"previous map")?;

        let mut map = Omap::new(NonZeroU32::new(10_000).ok_or(Error::ObjectError)?);
        let part = map.parts.get_mut(0).ok_or(Error::ObjectError)?;
        part.add_object(PointObject::new(None, Point::new(3_000_000.0, 0.0)));

        let result = map.save(&path);
        assert!(
            matches!(
                result,
                Err(crate::format::Error::Xml(
                    crate::xml::Error::MapCoordOutOfBounds
                ))
            ),
            "the write error, not a cleanup error: {result:?}"
        );
        assert_eq!(fs::read(&path)?, b"previous map");
        assert!(!temporary_beside(&path)?, "the temporary is removed");
        fs::remove_file(path)?;
        Ok(())
    }

    /// Whether a temporary file [`Omap::save`] writes is left beside `path`,
    /// which is in the temporary directory.
    fn temporary_beside(path: &Path) -> TestResult<bool> {
        let prefix = format!("{}.omap-rs-", path.to_string_lossy());
        for entry in fs::read_dir(std::env::temp_dir())? {
            if entry?.path().to_string_lossy().starts_with(&prefix) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    #[test]
    fn save_replaces_the_file_and_leaves_no_temporary() -> TestResult {
        let path =
            std::env::temp_dir().join(format!("omap-rs-save-test-{}.omap", std::process::id()));
        fs::write(&path, b"previous map")?;
        let map = Omap::from_standard(Standard::Isom15000);

        map.save(&path)?;

        let read = Omap::open(&path)?;
        assert_eq!(read.symbol_set.len(), map.symbol_set.len());
        assert!(!temporary_beside(&path)?);
        fs::remove_file(path)?;
        Ok(())
    }
}
