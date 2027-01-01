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
mod nesting;
mod objects;
mod parts;
mod reader;
mod symbols;
mod tag;
mod templates;
mod units;
mod view;

pub use defaults::Standard;
pub use error::{Error, Result};

use std::io::{BufReader, Read, Write};

use quick_xml::{
    Writer,
    events::{BytesDecl, Event},
};

use crate::{
    Omap, colors::ColorSet, format, geo_referencing::GeoRef, parts::MapParts, symbols::SymbolSet,
    templates::Templates, view::View, warning::Warnings,
};
use format::{Reading, Warning};
use reader::XmlReader;
use tag::{Tag, new_line};

/// The `OpenOrienteering` Mapper XML format: `.omap` and `.xmap` files.
#[derive(Debug, Clone, Copy, Default)]
pub struct Xml;

impl format::Format for Xml {
    fn extensions(&self) -> &'static [&'static str] {
        &["omap", "xmap"]
    }

    fn read(&self, reader: &mut dyn Read) -> Result<Reading, format::Error> {
        Ok(read(reader)?)
    }

    fn write(&self, map: &Omap, writer: &mut dyn Write) -> Result<Vec<Warning>, format::Error> {
        Ok(write(map, writer)?)
    }
}

/// Reads a map in the `OpenOrienteering` Mapper XML format, with a warning for what
/// the map could not hold of it, such as an object without geometry.
///
/// Some things are left out without a warning: the `undo`, `redo` and `print`
/// sections of the file, a path of a single point next to others, and the mark for
/// gaps in a path, which Mapper only uses while it draws. Most values of colors,
/// templates and the view that cannot be read get their default, and an object without
/// a readable symbol has none.
/// Everything else is kept when written.
///
/// The sections `georeferencing`, `colors`, `symbols` and `parts` are required.
/// `notes`, `templates` and `view` can be left out.
///
/// # Errors
///
/// Returns an error if a required section is missing, any section cannot be
/// parsed, or the file ends too early.
pub fn read(reader: impl Read) -> Result<Reading> {
    let (mut reader, root) = XmlReader::open(BufReader::new(reader))?;
    format_info::check_root(&root)?;

    let mut georef = None;
    let mut colors = None;
    let mut symbols = None;
    let mut parts = None;

    let mut notes = String::new();
    let mut templates = Templates::default();
    let mut view = View::default();
    let mut warnings = Warnings::default();

    reader.children("map", |reader, name, element| {
        match name {
            "notes" => notes = reader.text()?,
            "georeferencing" => georef = Some(GeoRef::parse(reader, element)?),
            "colors" => colors = Some(ColorSet::parse(reader)?),
            "symbols" => {
                let (_, colors) = colors.as_ref().ok_or(Error::MissingElement("colors"))?;
                symbols = Some(SymbolSet::parse(reader, element, colors, &mut warnings)?);
            }
            "parts" => {
                let symbols = symbols.as_ref().ok_or(Error::MissingElement("symbols"))?;
                parts = Some(MapParts::parse(reader, element, symbols, &mut warnings)?);
            }
            "templates" => templates = Templates::parse(reader, element)?,
            "view" => view = View::parse(reader, element, &mut templates)?,
            _ => (),
        }
        Ok(())
    })?;

    let (parts, objects) = parts.ok_or(Error::MissingElement("parts"))?;
    let (color_set, file_colors) = colors.ok_or(Error::MissingElement("colors"))?;
    for index in file_colors.unknown() {
        warnings.add(Warning::UnknownColor(index));
    }
    let map = Omap {
        notes,
        geo_referencing: georef.ok_or(Error::MissingElement("georeferencing"))?,
        contour_interval: None,
        color_set,
        symbol_set: symbols.ok_or(Error::MissingElement("symbols"))?,
        parts,
        objects,
        templates,
        view,
    };
    Ok(Reading {
        map,
        warnings: warnings.into_vec(),
    })
}

/// Writes `map` in the `OpenOrienteering` Mapper XML format, and returns what
/// Mapper could not hold of it.
///
/// The format cannot hold a reference to a removed color or symbol, so the
/// map is written as [`Omap::prune_dangling_references`] would leave it.
///
/// Symbols are written in the order the symbol set holds them. Call
/// [`crate::symbols::SymbolSet::sort`] first to write them by
/// [`crate::Code`].
///
/// # Errors
///
/// Returns an error if the output cannot be written, a coordinate is out of
/// range, more symbols are in each other than [`read`] accepts, or
/// [`Omap::validate`] fails, as writing would lose what it reports.
pub fn write(map: &Omap, writer: impl Write) -> Result<Vec<Warning>> {
    map.validate()?;
    if !map.symbol_set.values().all(nesting::fits) {
        return Err(Error::TooDeep);
    }
    let mut writer = Writer::new(writer);
    writer.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))?;
    new_line(&mut writer)?;
    format_info::root().content(&mut writer, |writer| {
        new_line(writer)?;
        Tag::new("notes").text(writer, &map.notes)?;
        new_line(writer)?;
        map.geo_referencing.write(writer)?;
        new_line(writer)?;
        map.color_set.write(writer)?;
        new_line(writer)?;
        // Keeps versions of Mapper before 0.6 from reading what they cannot.
        let barrier = Tag::new("barrier")
            .attr("version", 6)
            .attr("required", "0.6.0");
        barrier.content(writer, |writer| {
            new_line(writer)?;
            map.symbol_set.write(writer, &map.color_set)?;
            new_line(writer)?;
            map.parts.write(writer, &map.objects, &map.symbol_set)?;
            new_line(writer)?;
            let visibilities = map.templates.write(writer)?;
            new_line(writer)?;
            map.view.write(writer, visibilities)?;
            new_line(writer)
        })?;
        new_line(writer)
    })?;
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
        map.add_object(PointObject::new(None, Point::new(3_000_000.0, 0.0)));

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
