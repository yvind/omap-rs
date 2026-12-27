//! Writing objects, the inverse of reading them.
//!
//! Every part's objects go into the file's one object index. An object is
//! written once for each number its symbol was written under: once, or once
//! per part of a combined symbol broken down.

use std::collections::HashMap;
use std::io::Cursor;

use binrw::BinWrite as _;
use geo_types::Coord;

use super::{LAYER_TAG, ObjectHeader, ObjectIndexEntry, ObjectType};
use crate::Omap;
use crate::objects::{
    BezierPath, HorizontalAlign, MapObject, TextGeometry, TextObject, VertexMarks, VerticalAlign,
};
use crate::ocd::geometry::{BothMarks, closes, rotate, write_rings};
use crate::ocd::strings::{ParameterString, kind};
use crate::ocd::symbols::raw::{BaseSymbol, SymbolType};
use crate::ocd::symbols::{WrittenSymbols, is_empty};
use crate::ocd::units::{FileCoord, mm, to_tenths_of_degree};
use crate::ocd::{Error, Result};
use crate::symbols::{AreaOrLineSymbol, FillPattern, Symbol, SymbolId, SymbolSet};
use crate::warning::{Issue, Warnings};

/// The symbol number of an object without a symbol.
const NO_SYMBOL: i32 = -1;

/// The most text an object holds, in bytes, as Mapper writes it.
const MAX_TEXT_BYTES: usize = 8192;

/// Text is stored in chunks of this many bytes.
const TEXT_CHUNK_BYTES: usize = 64;

/// The size of the box estimated around point text, relative to its font
/// size: a character's width and a line's height.
const CHARACTER_WIDTH: f64 = 0.6;
const LINE_HEIGHT: f64 = 1.2;

/// The objects as written, with their index entries.
type ObjectItems = Vec<(ObjectIndexEntry, Vec<u8>)>;

/// Write every object of `map`, and the names of the layers they were imported
/// from.
pub(crate) fn write_objects(
    map: &Omap,
    symbols: &WrittenSymbols,
    warnings: &mut Warnings,
) -> Result<(ObjectItems, Vec<ParameterString>)> {
    if map.parts.len() > 1 {
        warnings.map(Issue::MapParts);
    }
    let no_symbol = BaseSymbol::new(NO_SYMBOL, SymbolType::Unknown(0));
    let mut symbol_traits: HashMap<SymbolId, SymbolTraits> = HashMap::new();
    let mut items = Vec::new();
    let mut layers = Layers::default();
    for (index, object) in map.iter_all_objects().enumerate() {
        let tags = &object.metadata().tags;
        if tags.keys().any(|key| key != LAYER_TAG) {
            warnings.map(Issue::ObjectTags);
        }
        match object {
            MapObject::Text(text)
                if matches!(text.geometry, TextGeometry::WrapBox(_))
                    && !matches!(text.v_align, VerticalAlign::Top) =>
            {
                warnings.map(Issue::BoxTextAlignment);
            }
            MapObject::Area(area) if area.pattern_rotation.coord != Coord::zero() => {
                warnings.map(Issue::PatternOrigins);
            }
            _ => (),
        }
        if becomes_closed(object) {
            warnings.map(Issue::OpenPathClosed);
        }
        let symbol = object
            .symbol()
            .and_then(|id| Some((id, map.symbol_set.get(id)?.symbol())));
        let written_as = match (object, symbol) {
            (_, None) => vec![&no_symbol],
            (MapObject::Text(text), Some((id, _))) => {
                symbols.of_text(id, text).into_iter().collect()
            }
            (_, Some((id, _))) => symbols.of(id),
        };
        if written_as.is_empty() {
            warnings.object(index, Issue::ObjectOfEmptySymbol);
        }
        let traits = symbol.map_or(SymbolTraits::NONE, |(id, symbol)| {
            *symbol_traits
                .entry(id)
                .or_insert_with(|| SymbolTraits::of(symbol, &map.symbol_set))
        });
        if traits.is_mark_lost && has_both_marks(object) {
            warnings.map(Issue::CornerAndDashPoints);
        }
        if traits.has_fixed_pattern
            && matches!(object, MapObject::Area(area) if area.pattern_rotation.rotation != 0.)
        {
            warnings.map(Issue::FixedPatterns);
        }
        let layer = match tags.get(LAYER_TAG) {
            Some(name) => layers.number(name)?,
            None => 0,
        };
        let font_size = match symbol {
            Some((_, Symbol::Text(text))) => text.font_size.get(),
            _ => 4.,
        };
        for symbol in written_as {
            let written = write_object(
                object,
                symbol,
                traits.both_marks,
                font_size,
                index,
                warnings,
            )?;
            if written.is_empty() {
                warnings.map(Issue::NoGeometry);
            }
            for (mut entry, bytes) in written {
                if object.metadata().is_hidden {
                    entry.status = ObjectIndexEntry::HIDDEN;
                }
                entry.layer = layer;
                items.push((entry, bytes));
            }
        }
    }
    Ok((items, layers.strings))
}

/// The layers that objects were imported from, numbered from 1.
#[derive(Default)]
struct Layers<'a> {
    numbers: HashMap<&'a str, i16>,
    strings: Vec<ParameterString>,
}

impl<'a> Layers<'a> {
    /// The number of the layer called `name`.
    fn number(&mut self, name: &'a str) -> Result<i16> {
        if let Some(&number) = self.numbers.get(name) {
            return Ok(number);
        }
        let number = i16::try_from(self.numbers.len() + 1)
            .map_err(|_too_many| Error::TooMany("layers of imported objects"))?;
        let mut string = ParameterString::new(kind::IMPORT_LAYER, name);
        string.push('n', number);
        self.strings.push(string);
        self.numbers.insert(name, number);
        Ok(number)
    }
}

/// What the lines and areas a symbol draws mean for its objects.
#[derive(Clone, Copy)]
struct SymbolTraits {
    /// As Mapper chooses it: a dash point on a dashed line without a dash symbol, a
    /// corner point otherwise.
    both_marks: BothMarks,
    /// Whether the mark it does not get would make a difference.
    is_mark_lost: bool,
    /// Whether a pattern does not turn with the object.
    has_fixed_pattern: bool,
}

impl SymbolTraits {
    /// Of an object without a symbol.
    const NONE: Self = Self {
        both_marks: BothMarks::AsCorner,
        is_mark_lost: false,
        has_fixed_pattern: false,
    };

    fn of(symbol: &Symbol, symbols: &SymbolSet) -> Self {
        let mut lines = Vec::new();
        let mut areas = Vec::new();
        let reached = symbols.symbols_reached_by(symbol).map(|(_, part)| part);
        for symbol in std::iter::once(symbol).chain(reached) {
            match symbol {
                Symbol::Line(line) => lines.push(&**line),
                Symbol::Area(area) => areas.push(&**area),
                Symbol::CombinedLine(combined) => lines.extend(combined.private_components()),
                Symbol::CombinedArea(combined) => {
                    for part in combined.private_components() {
                        match part {
                            AreaOrLineSymbol::Line(line) => lines.push(line),
                            AreaOrLineSymbol::Area(area) => areas.push(area),
                        }
                    }
                }
                Symbol::Point(_) | Symbol::Text(_) | Symbol::Rectangle(_) => (),
            }
        }
        let is_dashed = lines.iter().any(|line| line.is_dashed);
        let has_dash_symbol = lines
            .iter()
            .filter_map(|line| line.dash_symbol.as_deref())
            .any(|dash_symbol| !is_empty(dash_symbol));
        Self {
            both_marks: if is_dashed && !has_dash_symbol {
                BothMarks::AsDashPoint
            } else {
                BothMarks::AsCorner
            },
            is_mark_lost: is_dashed && has_dash_symbol,
            has_fixed_pattern: areas.iter().flat_map(|area| &area.patterns).any(|pattern| {
                match pattern {
                    FillPattern::LinePattern { rotatable, .. }
                    | FillPattern::PointPattern { rotatable, .. } => !rotatable,
                }
            }),
        }
    }
}

/// Whether `object` has an open path that OCAD closes.
fn becomes_closed(object: &MapObject) -> bool {
    match object {
        MapObject::Line(line) => closes(&line.geometry),
        MapObject::Area(area) => area
            .geometry
            .rings()
            .any(|ring| !ring.is_empty() && !ring.is_closed()),
        MapObject::Text(text) => {
            matches!(&text.geometry, TextGeometry::Path(path) if closes(path))
        }
        MapObject::Point(_) | MapObject::Rectangle(_) => false,
    }
}

fn has_both_marks(object: &MapObject) -> bool {
    let is_both = |marks: &VertexMarks| marks.is_corner && marks.is_dash_point;
    let has_both = |path: &BezierPath| path.vertex_marks().iter().any(is_both);
    match object {
        MapObject::Line(line) => has_both(&line.geometry),
        MapObject::Area(area) => area.geometry.rings().any(has_both),
        MapObject::Point(_) | MapObject::Text(_) | MapObject::Rectangle(_) => false,
    }
}

/// `object` written under `symbol`: one object, or, for an area drawn by a line
/// symbol, one per path, since OCAD knows holes only in areas. None if it
/// has no geometry.
fn write_object(
    object: &MapObject,
    symbol: &BaseSymbol,
    both: BothMarks,
    font_size: f64,
    index: usize,
    warnings: &mut Warnings,
) -> Result<ObjectItems> {
    let mut header = ObjectHeader {
        symbol: symbol.number,
        ..ObjectHeader::default()
    };
    let mut text = Vec::new();
    let coords: Vec<Vec<FileCoord>> = match object {
        MapObject::Point(point) => {
            header.object_type = ObjectType::Point;
            header.angle = to_tenths_of_degree(point.rotation);
            vec![vec![FileCoord::from_coord(point.geometry.0)?]]
        }
        MapObject::Line(line) => {
            header.object_type = ObjectType::Line;
            vec![write_rings([&line.geometry], both)?]
        }
        MapObject::Area(area) if symbol.symbol_type == SymbolType::Line => {
            header.object_type = ObjectType::Line;
            let paths = area.geometry.rings();
            paths
                .map(|path| write_rings([path], both))
                .collect::<Result<_>>()?
        }
        MapObject::Area(area) => {
            header.object_type = ObjectType::Area;
            header.angle = to_tenths_of_degree(area.pattern_rotation.rotation);
            vec![write_rings(area.geometry.rings(), both)?]
        }
        MapObject::Rectangle(rectangle) => {
            header.object_type = ObjectType::Rectangle;
            header.angle = to_tenths_of_degree(rectangle.rotation());
            let corners = rectangle.corners.into_iter();
            vec![corners.map(FileCoord::from_coord).collect::<Result<_>>()?]
        }
        MapObject::Text(object) => {
            if !matches!(object.geometry, TextGeometry::Path(_)) {
                header.angle = to_tenths_of_degree(object.rotation);
            }
            text = text_units(&object.text, index, warnings);
            let (object_type, coords) = text_coords(object, font_size)?;
            header.object_type = object_type;
            vec![coords]
        }
    };
    header.text_length = u16::try_from(text.len() / 4)
        .map_err(|_too_long| Error::TooMany("characters in a text"))?;
    coords
        .into_iter()
        .filter(|coords| !coords.is_empty())
        .map(|coords| {
            header.coord_count = u32::try_from(coords.len())
                .map_err(|_too_many| Error::TooMany("object coordinates"))?;
            object_item(&header, &coords, &text, mm(symbol.extent))
        })
        .collect()
}

/// The index entry and bytes of an object. The entry's box is grown by `extent`,
/// in millimetres, for what the symbol draws beyond the coordinates, as OCAD
/// writes it.
fn object_item(
    header: &ObjectHeader,
    coords: &[FileCoord],
    text: &[u16],
    extent: f64,
) -> Result<(ObjectIndexEntry, Vec<u8>)> {
    let mut bytes = Cursor::new(Vec::new());
    header.write_le(&mut bytes)?;
    for coord in coords {
        coord.write_le(&mut bytes)?;
    }
    for unit in text {
        unit.write_le(&mut bytes)?;
    }
    let bytes = bytes.into_inner();
    let corner = |pick: fn(f64, f64) -> f64, start: f64, by: f64| {
        let start = Coord { x: start, y: start };
        let corner = coords.iter().fold(start, |corner, coord| Coord {
            x: pick(corner.x, coord.coord().x),
            y: pick(corner.y, coord.coord().y),
        });
        // A symbol reaching past the coordinate range only clips its box.
        FileCoord::from_coord(corner + Coord { x: by, y: by })
            .or_else(|_out_of_range| FileCoord::from_coord(corner))
    };
    let entry = ObjectIndexEntry {
        bottom_left: corner(f64::min, f64::INFINITY, -extent)?,
        top_right: corner(f64::max, f64::NEG_INFINITY, extent)?,
        // Mapper writes the object's padded size in bytes, which OCAD
        // needs, though the documentation says coordinates.
        size: u32::try_from(bytes.len().next_multiple_of(8))
            .map_err(|_too_large| Error::TooMany("object data"))?,
        symbol: header.symbol,
        object_type: header.object_type,
        status: ObjectIndexEntry::NORMAL,
        ..ObjectIndexEntry::default()
    };
    Ok((entry, bytes))
}

/// `text` as the file stores it: UTF-16 with CR LF line breaks, a leading
/// line break doubled since reading drops one, zero-terminated and padded to
/// whole chunks. A NUL would end the text, so it becomes a space.
fn text_units(text: &str, index: usize, warnings: &mut Warnings) -> Vec<u16> {
    let mut text = text.replace('\0', " ");
    if text.starts_with('\n') {
        text.insert(0, '\n');
    }
    let text = text.replace('\n', "\r\n");
    let max_units = MAX_TEXT_BYTES / 2 - 1;
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if units.len() > max_units {
        warnings.object(index, Issue::LongText);
        units.truncate(max_units);
        // Do not leave half a surrogate pair.
        if units
            .last()
            .is_some_and(|unit| (0xd800..0xdc00).contains(unit))
        {
            units.pop();
        }
    }
    units.push(0);
    units.resize(units.len().next_multiple_of(TEXT_CHUNK_BYTES / 2), 0);
    units
}

/// The object type and coordinates of a text object. Box text is its four
/// corners counter-clockwise from the bottom left, text along a path is that
/// path. Point text is its anchor
/// followed by the corners of a box around it, which is only estimated from
/// the font size: the map model knows nothing of font metrics.
fn text_coords(text: &TextObject, font_size: f64) -> Result<(ObjectType, Vec<FileCoord>)> {
    let corners = |center: Coord, width: f64, height: f64| {
        [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, y)| {
            center
                + rotate(
                    Coord {
                        x: x * width / 2.,
                        y: y * height / 2.,
                    },
                    text.rotation,
                )
        })
    };
    match &text.geometry {
        TextGeometry::Path(path) => Ok((
            ObjectType::LineText,
            write_rings([&**path], BothMarks::AsCorner)?,
        )),
        TextGeometry::WrapBox(wrap) => {
            let coords = corners(wrap.anchor, wrap.width.get(), wrap.height.get())
                .into_iter()
                .map(FileCoord::from_coord)
                .collect::<Result<Vec<_>>>()?;
            Ok((ObjectType::FormattedText, coords))
        }
        TextGeometry::SingleAnchor(anchor) => {
            let lines: Vec<&str> = text.text.lines().collect();
            let longest = lines
                .iter()
                .map(|line| line.chars().count())
                .max()
                .unwrap_or(0);
            let width = longest as f64 * CHARACTER_WIDTH * font_size;
            let height = lines.len().max(1) as f64 * LINE_HEIGHT * font_size;
            let center = Coord {
                x: match text.h_align {
                    HorizontalAlign::Left | HorizontalAlign::Justified => width / 2.,
                    HorizontalAlign::HCenter => 0.,
                    HorizontalAlign::Right => -width / 2.,
                },
                y: match text.v_align {
                    VerticalAlign::Top => -height / 2.,
                    VerticalAlign::VCenter => 0.,
                    VerticalAlign::Baseline | VerticalAlign::Bottom => height / 2.,
                },
            };
            let mut coords = vec![FileCoord::from_coord(*anchor)?];
            for corner in corners(Coord::zero(), width, height) {
                let corner = *anchor + rotate(center, text.rotation) + corner;
                coords.push(FileCoord::from_coord(corner)?);
            }
            Ok((ObjectType::UnformattedText, coords))
        }
    }
}
