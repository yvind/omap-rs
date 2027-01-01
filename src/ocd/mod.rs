//! Reading and writing the OCAD format (`.ocd`), versions 12 and 2018.
//!
//! The domain types know nothing of the format: everything about how a map is
//! laid out in an OCAD file, including how handles become the file's color and
//! symbol numbers, lives here.
//!
//! OCAD and the map model do not describe exactly the same things. Reading
//! and writing never fail on a feature only one side has: they skip or
//! approximate it, and report a [`Warning`] for what the map draws
//! differently. What only OCAD's own settings hold, such as print and export
//! settings or display options the map has no place for, is left out
//! without one, as Mapper leaves it out.
//!
//! The layer an object was imported from is its tag `Layer`, the only tag OCAD has a
//! place for.

mod colors;
mod error;
mod file;
mod geometry;
mod georef;
mod objects;
mod strings;
mod symbols;
mod templates;
mod units;
mod view;

pub use crate::format::{Issue, Reading, Warning};
pub use error::{Error, Result};

use std::io::{Read, Write};
use std::num::NonZeroU32;

use crate::warning::Warnings;
use crate::{Omap, format};
use colors::ColorWriter;
use file::{FileHeader, Layout, OCAD_MARK, OcdFile};

/// The OCAD format: `.ocd` files.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ocd;

impl format::Format for Ocd {
    fn extensions(&self) -> &'static [&'static str] {
        &["ocd"]
    }

    fn read(&self, reader: &mut dyn Read) -> std::result::Result<Reading, format::Error> {
        Ok(read(reader)?)
    }

    fn write(
        &self,
        map: &Omap,
        writer: &mut dyn Write,
    ) -> std::result::Result<Vec<Warning>, format::Error> {
        Ok(write(map, writer)?)
    }
}

/// The symbol set name a map read from OCAD gets, as Mapper names it.
const SYMBOL_SET_NAME: &str = "OCD";

/// The scale a map gets when its file does not state one.
const DEFAULT_SCALE: NonZeroU32 = NonZeroU32::new(15_000).expect("15000 is not zero");

/// Read a map in the OCAD format, versions 12 or 2018.
///
/// # Errors
///
/// Returns an error if the input cannot be read, is not an OCAD file, is of
/// another OCAD version, or is damaged.
pub fn read(mut reader: impl Read) -> Result<Reading> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    let file = OcdFile::new(bytes)?;
    let mut warnings = Warnings::default();

    let strings = strings::read_strings(&file, &mut warnings)?;
    let (colors, color_numbers) = colors::read_colors(&strings, &mut warnings);
    let (symbols, symbol_numbers) = symbols::read_symbols(&file, &color_numbers, &mut warnings)?;
    let objects = objects::read_objects(&file, &strings, &symbols, &symbol_numbers, &mut warnings)?;
    symbols::warn_about_alignment(&symbols, &symbol_numbers, &objects, &mut warnings);

    let (geo_referencing, grid_spacing) =
        georef::read_georef(&strings, DEFAULT_SCALE, &mut warnings);

    let mut map = Omap::new(DEFAULT_SCALE);
    map.notes = view::read_notes(&strings);
    map.geo_referencing = geo_referencing;
    map.color_set = colors;
    map.symbol_set = symbols;
    map.symbol_set.name = SYMBOL_SET_NAME.to_owned();
    for object in objects {
        map.add_object(object);
    }
    map.templates = templates::read_templates(&strings, &mut warnings);
    map.view = view::read_view(&strings, grid_spacing);
    Ok(Reading {
        map,
        warnings: warnings.into_vec(),
    })
}

/// The version this crate writes.
const WRITTEN_VERSION: u16 = 12;

/// Write `map` in the OCAD format, version 12, and return what the file
/// could not hold of it.
///
/// The format cannot hold a reference to a removed color or symbol, so the
/// map is written as [`Omap::prune_dangling_references`] would leave it. The
/// map itself is not changed.
///
/// # Errors
///
/// Returns an error if the output cannot be written, the map is too large for
/// the format, or [`Omap::validate`] fails, as writing would lose what it
/// reports.
pub fn write(map: &Omap, mut writer: impl Write) -> Result<Vec<Warning>> {
    map.validate()?;
    let mut map = map.clone();
    map.prune_dangling_references();
    let map = &map;

    let mut warnings = Warnings::default();
    if map.contour_interval.is_some() {
        warnings.map(Issue::ContourInterval);
    }
    let colors = ColorWriter::new(&map.color_set, &map.symbol_set)?;
    let written_symbols = symbols::write_symbols(map, &colors, &mut warnings)?;
    let (objects, layers) = objects::write_objects(map, &written_symbols, &mut warnings)?;
    colors::warn_about_rgb(&map.color_set, &mut warnings);
    let mut strings = colors.strings(&map.color_set);
    strings.push(georef::write_georef(
        &map.geo_referencing,
        &map.view.grid,
        &mut warnings,
    ));
    strings.extend(templates::write_templates(&map.templates, &mut warnings));
    strings.extend(layers);
    strings.extend(view::write_notes(&map.notes));
    strings.push(view::write_view(&map.view));

    let mut layout = Layout::new();
    let mut header = FileHeader {
        mark: OCAD_MARK,
        version: WRITTEN_VERSION,
        ..FileHeader::default()
    };
    header.first_string_block = layout.add_index(strings::string_items(&strings)?)?;
    header.first_symbol_block = layout.add_index(written_symbols.items)?;
    header.first_object_block = layout.add_index(objects)?;
    writer.write_all(&layout.finish(&header)?)?;
    writer.flush()?;
    Ok(warnings.into_vec())
}
