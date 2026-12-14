//! Reading and writing the `OpenOrienteering` Mapper XML format (`.omap`,
//! `.xmap`).
//!
//! The domain types know nothing of the format: everything about how a map is
//! laid out as XML, including how handles become the format's integer
//! indices, lives here.

mod attrs;
mod colors;
mod defaults;
mod error;
mod format_info;
mod georef;
mod objects;
mod parts;
mod symbols;
mod templates;
mod text;
mod units;
mod view;

pub use defaults::Standard;
pub use error::{CoordinateComponent, Error, ObjectKind, Result, Section};
pub(in crate::xml) use text::{read_text, write_notes};

use std::io::{BufReader, Read, Write};

use quick_xml::{
    Reader, Writer,
    events::{BytesEnd, Event},
};

use crate::{
    Omap, colors::ColorSet, format, geo_referencing::GeoRef, parts::MapParts, symbols::SymbolSet,
    templates::Templates, view::View,
};
use format_info::{OmapVersion, XmlDeclaration};

/// The `OpenOrienteering` Mapper XML format: `.omap` and `.xmap` files.
#[derive(Debug, Clone, Copy, Default)]
pub struct Xml;

impl format::Format for Xml {
    fn extensions(&self) -> &'static [&'static str] {
        &["omap", "xmap"]
    }

    fn read(&self, reader: &mut dyn Read) -> std::result::Result<Omap, format::Error> {
        read(reader).map_err(format::Error::Xml)
    }

    fn write(&self, map: &Omap, writer: &mut dyn Write) -> std::result::Result<(), format::Error> {
        write(map, writer).map_err(format::Error::Xml)
    }
}

/// Reads a map in the `OpenOrienteering` Mapper XML format.
///
/// Parsing is intentionally permissive for some sections.
/// This function falls back to sensible defaults
/// for `notes`, `templates`, or `view`
/// if those sections cannot be parsed
///
/// `barrier`s, `undo` and `redo` sections of the file are ignored
///
/// The core sections `georeferencing`, `colors`, `symbols`, and `parts`
/// must still parse successfully or else loading fails.
///
/// # Errors
///
/// Returns an error if `georeferencing`, `colors`, `symbols` or `parts`
/// cannot be parsed.
pub fn read(reader: impl Read) -> Result<Omap> {
    let mut reader = Reader::from_reader(BufReader::new(reader));
    reader.config_mut().expand_empty_elements = true;

    let mut georef = None;
    let mut colors = None;
    let mut symbols = None;
    let mut parts = None;

    let mut notes = String::new();
    let mut templates = Templates::default();
    let mut view = View::default();

    let mut xml_buf = Vec::new();
    loop {
        match reader.read_event_into(&mut xml_buf)? {
            Event::Decl(dec) => XmlDeclaration::parse(dec)?,
            Event::Start(bytes_start) => match bytes_start.local_name().as_ref() {
                "map" => OmapVersion::parse(&bytes_start)?,
                "notes" => notes = read_text(&mut reader).unwrap_or_default(),
                "georeferencing" => georef = Some(GeoRef::parse(&mut reader, &bytes_start)?),
                "colors" => colors = Some(ColorSet::parse(&mut reader, &bytes_start)?),
                "symbols" => {
                    if let Some(colors) = &colors {
                        symbols = Some(SymbolSet::parse(&mut reader, &bytes_start, colors)?);
                    } else {
                        return Err(Error::SectionOutOfOrder {
                            section: Section::Symbols,
                            required_before: Section::Colors,
                        });
                    }
                }
                "parts" => {
                    if let Some(symbols) = &symbols {
                        parts = Some(MapParts::parse(&mut reader, symbols)?);
                    } else {
                        return Err(Error::SectionOutOfOrder {
                            section: Section::Parts,
                            required_before: Section::Symbols,
                        });
                    }
                }
                "templates" => {
                    templates = Templates::parse(&mut reader, &bytes_start).unwrap_or_default();
                }
                "view" => {
                    view =
                        View::parse(&mut reader, &bytes_start, &mut templates).unwrap_or_default();
                }
                _ => (),
            },
            Event::End(bytes_end) => {
                if bytes_end.local_name().as_ref() == "map" {
                    break;
                }
            }
            Event::Eof => break,
            _ => (),
        }
    }

    Ok(Omap {
        notes,
        geo_referencing: georef.ok_or(Error::MissingRequiredSection(Section::Georeferencing))?,
        color_set: colors.ok_or(Error::MissingRequiredSection(Section::Colors))?,
        symbol_set: symbols.ok_or(Error::MissingRequiredSection(Section::Symbols))?,
        parts: parts.ok_or(Error::MissingRequiredSection(Section::Parts))?,
        templates,
        view,
    })
}

/// Writes `map` in the `OpenOrienteering` Mapper XML format.
///
/// Symbols are written in the order the symbol set holds them. Call
/// [`crate::symbols::SymbolSet::sort`] first to write them by
/// [`crate::Code`].
///
/// # Errors
///
/// Returns an error if any of the map data cannot be serialized.
pub fn write(map: &Omap, writer: impl Write) -> Result<()> {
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
    // write symbols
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
    // write eof
    writer.write_event(Event::End(BytesEnd::new("map")))?;
    writer.get_mut().flush()?;
    Ok(())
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
