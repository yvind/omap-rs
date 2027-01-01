//! Reading and writing a map as text with a line of JSON for each color, symbol,
//! part, template and object (`.rsmap`).
//!
//! The other formats belong to a program, and leave out what it lacks. This one
//! holds everything an [`Omap`] does but how it is looked at: [`Omap::view`] and the
//! current part, which would change the file without a change to the map. A map that
//! is read has the default view, and its first part is current.
//!
//! A change to one object changes one line, so version control can show and merge
//! changes to a map.
//!
//! # The file
//!
//! Each line is an object with one key, which says what the line is:
//!
//! ```json
//! {"map":{"version":1,"symbol_set":"ISOM 2017-2","contour_interval":5.0}}
//! {"geo_referencing":{"scale_denominator":15000,"...":"..."}}
//! {"color":{"id":21,"is":{"...":"..."}}}
//! {"symbol":{"id":35,"is":{"...":"..."}}}
//! {"part":{"id":7,"name":"Map"}}
//! {"line":{"id":[1,90210],"part":7,"symbol":35,"path":"M0 0l5 5"}}
//! ```
//!
//! - `map` comes first and has the version of the format. `geo_referencing` is
//!   required. `template_defaults` can be left out.
//! - `contour_interval` is in metres, and left out if it is not known.
//! - Colors, symbols, parts and objects refer to each other by `id`, which stays
//!   the same when the map is read and written again. That of an object is two
//!   numbers. Objects are in the order of them.
//! - The objects are the lines `point`, `line`, `area`, `text` and `rectangle`.
//!   Coordinates are in mm of paper, as `[x, y]`.
//! - A `path` is SVG path data in mm, with `y` up: `M` starts it, `l` and `c` go to
//!   the next vertex by offsets from the last, `L` and `C` by coordinates, and `z` is
//!   for a path without ends, as every ring of an area is. The rings of an area follow
//!   each other, and an empty path is `M` alone. `marks` has the vertices that are
//!   corners and dash points, and those a gap starts at, counted from 0 through the
//!   whole `path`.
//! - Inside a color or symbol, `{"@color": 21}` and `{"@symbol": 35}` refer to
//!   others, and `{"@path": ...}` has a path as above. These encodings apply
//!   only to reference and path fields of the color and symbol records.
//! - A field of an object or symbol that is the default of its type, such as false or
//!   0, is left out.
//!
//! Colors, symbols, templates and the settings of the map have the same fields as
//! their types in this crate. A change to those types must keep reading files of
//! this version, or raise it.

mod error;
mod objects;
mod path;
mod refs;

pub use error::{Error, Result};

use std::io::{Read, Write};
use std::num::NonZeroU32;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    Omap, PositiveF64,
    collection::Collection,
    colors::ColorSet,
    format,
    objects::MapObjects,
    parts::{MapPart, MapParts},
    references::{Live, References as _},
    symbols::SymbolSet,
    templates::{TemplateEntry, Templates},
    view::View,
    warning::{Issue, Warnings},
};
use format::{Reading, Warning};
use objects::{Area, Line, Point, Rectangle, Text};
use refs::{Refs, checked_value};

/// The version written, and the highest one read.
const VERSION: u32 = 1;

/// What starts a line that version control left in a file it could not merge.
const CONFLICT_MARKS: [&[u8]; 4] = [b"<<<<<<<", b"|||||||", b"=======", b">>>>>>>"];

/// A map as lines of JSON: `.rsmap` files. See the [module docs](self).
#[derive(Debug, Clone, Copy, Default)]
pub struct Rsmap;

impl format::Format for Rsmap {
    fn extensions(&self) -> &'static [&'static str] {
        &["rsmap"]
    }

    fn read(&self, reader: &mut dyn Read) -> Result<Reading, format::Error> {
        Ok(read(reader)?)
    }

    fn write(&self, map: &Omap, writer: &mut dyn Write) -> Result<Vec<Warning>, format::Error> {
        write(map, writer)?;
        Ok(Vec::new())
    }
}

/// What a line has.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Record {
    Map(Header),
    GeoReferencing(Value),
    TemplateDefaults(Value),
    Color(Item),
    Symbol(Item),
    Part(Part),
    Template(Template),
    Point(Point),
    Line(Line),
    Area(Area),
    Text(Text),
    Rectangle(Rectangle),
}

#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
    #[serde(default)]
    symbol_set: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    contour_interval: Option<PositiveF64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    notes: String,
}

/// A color or symbol.
#[derive(Serialize, Deserialize)]
struct Item {
    id: NonZeroU32,
    is: Value,
}

#[derive(Serialize, Deserialize)]
struct Part {
    id: NonZeroU32,
    name: String,
}

#[derive(Serialize, Deserialize)]
struct Template {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    in_front: bool,
    is: Value,
}

/// Writes `map`, all of it but its view, which part is current, and references to
/// removed colors and symbols, which are left out as
/// [`Omap::prune_dangling_references`] does.
///
/// # Errors
///
/// Returns an error if the output cannot be written, a number is infinite or NaN, or
/// [`Omap::validate`] fails.
pub fn write(map: &Omap, mut writer: impl Write) -> Result<()> {
    map.validate()?;
    let mut map = map.clone();
    map.prune_dangling_references();
    let map = &map;

    let refs = Refs::of(&map.color_set, &map.symbol_set);
    let mut buffer = Vec::new();
    let mut put = |record: Record| {
        buffer.clear();
        serde_json::to_writer(&mut buffer, &record).map_err(std::io::Error::from)?;
        buffer.push(b'\n');
        writer.write_all(&buffer).map_err(Error::Io)
    };
    put(Record::Map(Header {
        version: VERSION,
        symbol_set: map.symbol_set.name.clone(),
        contour_interval: map.contour_interval,
        notes: map.notes.clone(),
    }))?;
    put(Record::GeoReferencing(
        checked_value(&map.geo_referencing).map_err(Error::Value)?,
    ))?;
    put(Record::TemplateDefaults(
        checked_value(&map.templates.defaults).map_err(Error::Value)?,
    ))?;

    for color in &map.color_set {
        put(Record::Color(Item {
            id: Collection::number(color.id()),
            is: refs.write_color(color.value()).map_err(Error::Value)?,
        }))?;
    }
    for symbol in &map.symbol_set {
        put(Record::Symbol(Item {
            id: Collection::number(symbol.id()),
            is: refs.write_symbol(symbol.value()).map_err(Error::Value)?,
        }))?;
    }
    for part in &map.parts {
        put(Record::Part(Part {
            id: Collection::number(part.id()),
            name: part.name.clone(),
        }))?;
    }
    let behind = map.templates.behind.iter().map(|entry| (false, entry));
    let in_front = map.templates.in_front.iter().map(|entry| (true, entry));
    for (in_front, entry) in behind.chain(in_front) {
        let is = checked_value(entry).map_err(Error::Value)?;
        put(Record::Template(Template { in_front, is }))?;
    }
    for (id, placed) in map.objects.numbered() {
        put(objects::to_record(id, placed)?)?;
    }
    writer.flush()?;
    Ok(())
}

/// Reads a map, with a warning for what does not fit together in the file, as can
/// happen when it was merged or edited by hand.
///
/// # Errors
///
/// Returns an error if the input cannot be read, is not such a file or is one of a
/// newer version, a line cannot be read, or a combined symbol contains itself
/// through its components.
pub fn read(mut reader: impl Read) -> Result<Reading> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    let mut lines = bytes
        .split(|&byte| byte == b'\n')
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim_ascii()))
        .filter(|(_, line)| !line.is_empty());
    let (_, first) = lines.next().ok_or(Error::NotAMap)?;
    let header = read_header(first)?;

    let mut geo_referencing = None;
    let mut templates = Templates::default();
    let mut color_set = ColorSet::new();
    let mut symbol_set = SymbolSet::new(header.symbol_set);
    let refs = Refs::of(&color_set, &symbol_set);
    let mut parts = Collection::default();
    let mut found = Vec::new();
    for (number, line) in lines {
        if CONFLICT_MARKS.iter().any(|mark| line.starts_with(mark)) {
            return Err(Error::Conflict { line: number });
        }
        let unreadable = |source| Error::Line {
            line: number,
            source,
        };
        let same_id = Error::SameId { line: number };
        match serde_json::from_slice(line).map_err(unreadable)? {
            Record::Map(_) => return Err(Error::SecondMap { line: number }),
            Record::GeoReferencing(value) => {
                geo_referencing = Some(serde_json::from_value(value).map_err(unreadable)?);
            }
            Record::TemplateDefaults(value) => {
                templates.defaults = serde_json::from_value(value).map_err(unreadable)?;
            }
            Record::Color(Item { id, is }) => {
                let color = refs.read_color(is).map_err(unreadable)?;
                if !color_set.colors.push_numbered(id, color) {
                    return Err(same_id);
                }
            }
            Record::Symbol(Item { id, is }) => {
                let symbol = refs.read_symbol(is).map_err(unreadable)?;
                if !symbol_set.symbols.push_numbered(id, symbol) {
                    return Err(same_id);
                }
            }
            Record::Part(Part { id, name }) => {
                if !parts.push_numbered(id, MapPart { name }) {
                    return Err(same_id);
                }
            }
            Record::Template(Template { in_front, is }) => {
                let entry: TemplateEntry = serde_json::from_value(is).map_err(unreadable)?;
                if in_front {
                    templates.in_front.push(entry);
                } else {
                    templates.behind.push(entry);
                }
            }
            Record::Point(line) => found.push(objects::point(line).map_err(unreadable)?),
            Record::Line(line) => found.push(objects::line(line).map_err(unreadable)?),
            Record::Area(line) => found.push(objects::area(line).map_err(unreadable)?),
            Record::Text(line) => found.push(objects::text(line).map_err(unreadable)?),
            Record::Rectangle(line) => found.push(objects::rectangle(line).map_err(unreadable)?),
        }
    }

    let mut map = Omap {
        notes: header.notes,
        geo_referencing: geo_referencing.ok_or(Error::NoGeoReferencing)?,
        contour_interval: header.contour_interval,
        color_set,
        symbol_set,
        parts: MapParts::restored(parts),
        objects: MapObjects::new(),
        templates,
        view: View::default(),
    };
    let mut warnings = Warnings::default();
    objects::add(&mut map, found, &mut warnings);

    let live = Live::of(&map.color_set, &map.symbol_set);
    if map.color_set.values().any(|color| color.dangles(&live))
        || map.symbol_set.values().any(|symbol| symbol.dangles(&live))
    {
        warnings.map(Issue::MissingReferences);
        map.prune_dangling_references();
    }
    if let Some(symbol_index) = map.symbol_set.first_cycle() {
        return Err(crate::ValidationError::CombinedSymbolCycle { symbol_index }.into());
    }
    Ok(Reading {
        map,
        warnings: warnings.into_vec(),
    })
}

/// Reads the first line, whatever a newer version has in it.
fn read_header(line: &[u8]) -> Result<Header> {
    #[derive(Deserialize)]
    struct AnyVersion {
        map: Versioned,
    }
    #[derive(Deserialize)]
    struct Versioned {
        version: u32,
    }
    let Ok(any) = serde_json::from_slice::<AnyVersion>(line) else {
        return Err(Error::NotAMap);
    };
    if any.map.version > VERSION {
        return Err(Error::NewerVersion(any.map.version));
    }
    match serde_json::from_slice(line) {
        Ok(Record::Map(header)) => Ok(header),
        Ok(_) => Err(Error::NotAMap),
        Err(source) => Err(Error::Line { line: 1, source }),
    }
}
