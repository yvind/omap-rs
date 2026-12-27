//! Objects: the object index and the objects it lists.
//!
//! The file has no map parts, so every object goes into the map's one part,
//! as Mapper reads it. An object's symbol decides what kind of object it
//! becomes; an object without a symbol is placed by the file's object type.

use std::collections::HashMap;
use std::io::Cursor;

use binrw::{BinRead as _, binrw};
use geo_types::{Coord, Point};

use crate::NonNegativeF64;
use crate::objects::{
    AreaObject, LineObject, MapObject, PointObject, RectangleObject, TextGeometry, TextObject,
    VerticalAlign, WrapBox,
};
use crate::ocd::Result;
use crate::ocd::file::{IndexEntry, OcdFile};
use crate::ocd::geometry::{read_polygon, read_rings};
use crate::ocd::strings::{ParameterString, kind};
use crate::ocd::symbols::SymbolNumbers;
use crate::ocd::units::{FileCoord, radians};
use crate::symbols::{Symbol, SymbolRef, SymbolSet};
use crate::warning::{Issue, Warning, Warnings};

/// The tag for the name of the layer an object was on in the file it was imported
/// from, such as a DXF file. It is the only tag OCAD has a place for.
const LAYER_TAG: &str = "Layer";

/// An object index entry.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(super) struct ObjectIndexEntry {
    pub bottom_left: FileCoord,
    pub top_right: FileCoord,
    pub position: u32,
    /// The room the object has in the file. OCAD's documentation gives it as
    /// a number of coordinates, but Mapper writes bytes and OCAD reads that;
    /// the reader does not rely on it.
    pub size: u32,
    pub symbol: i32,
    pub object_type: ObjectType,
    pub encryption: u8,
    pub status: u8,
    pub view_type: u8,
    pub color: i16,
    pub group: i16,
    pub layer: i16,
    pub dataset_hash: u8,
    pub key_hash: u8,
}

impl ObjectIndexEntry {
    /// Status: deleted.
    pub(super) const DELETED: u8 = 0;
    /// Status: normal.
    pub(super) const NORMAL: u8 = 1;
    /// Status: hidden.
    pub(super) const HIDDEN: u8 = 2;
    /// Status: deleted, kept for undo.
    pub(super) const DELETED_FOR_UNDO: u8 = 3;

    /// View type: a course setting preview, modified or not, or a temporary
    /// object; none of them is part of the map.
    pub(super) const NOT_MAP_VIEW_TYPES: std::ops::RangeInclusive<u8> = 2..=4;
}

impl IndexEntry for ObjectIndexEntry {
    const SIZE: usize = 40;

    fn position(&self) -> u32 {
        self.position
    }

    fn is_live(&self) -> bool {
        self.symbol != 0
            && self.status != Self::DELETED
            && self.status != Self::DELETED_FOR_UNDO
            && !Self::NOT_MAP_VIEW_TYPES.contains(&self.view_type)
    }

    fn set_position(&mut self, position: u32) {
        self.position = position;
    }
}

/// An object's header; its coordinates, then its text, follow it.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(super) struct ObjectHeader {
    pub symbol: i32,
    pub object_type: ObjectType,
    pub customer: u8,
    /// Tenths of a degree, counter-clockwise.
    pub angle: i16,
    pub color: i32,
    pub line_width: u16,
    pub flags: u16,
    pub server_object_id: u32,
    /// 1/256 mm.
    pub height: u32,
    pub creation_date: f64,
    pub multi_representation_id: u32,
    pub modification_date: f64,
    pub coord_count: u32,
    /// The text's length, in 8-byte units.
    pub text_length: u16,
    pub object_string_length: u16,
    pub database_link_length: u16,
    pub object_string_type: u8,
    pub reserved: u8,
}

/// What an object is. An unknown value is no error, as for those of symbols.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ObjectType {
    /// Of an index entry that is not used.
    #[default]
    #[brw(magic = 0u8)]
    None,
    #[brw(magic = 1u8)]
    Point,
    #[brw(magic = 2u8)]
    Line,
    #[brw(magic = 3u8)]
    Area,
    #[brw(magic = 4u8)]
    UnformattedText,
    #[brw(magic = 5u8)]
    FormattedText,
    #[brw(magic = 6u8)]
    LineText,
    #[brw(magic = 7u8)]
    Rectangle,
    Unknown(u8),
}

/// An object as the file stores it.
struct FileObject {
    header: ObjectHeader,
    coords: Vec<FileCoord>,
    text: String,
}

/// Read every object in `file` that is not deleted, in file order.
pub(super) fn read_objects(
    file: &OcdFile,
    strings: &[ParameterString],
    symbols: &SymbolSet,
    numbers: &SymbolNumbers,
    warnings: &mut Warnings,
) -> Result<Vec<MapObject>> {
    let entries: Vec<ObjectIndexEntry> = file.index(file.header().first_object_block, warnings)?;
    let layers = layer_names(strings);
    let mut objects = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if entry.encryption != 0 {
            warnings.object(index, Issue::EncryptedObject);
            continue;
        }
        let object = read_object(file, entry.position)?;
        if object.header.object_string_length != 0 {
            warnings.map(Issue::CourseSettingData);
        }
        if object.header.database_link_length != 0 {
            warnings.map(Issue::DatabaseLinks);
        }
        let mut reader = ObjectReader {
            symbols,
            numbers,
            warnings,
            index,
        };
        let mut read = reader.map_objects(object);
        for object in &mut read {
            if entry.status == ObjectIndexEntry::HIDDEN {
                object.metadata_mut().is_hidden = true;
            }
            if entry.layer > 0 {
                // One without a name goes by its number.
                let name = layers.get(&entry.layer).cloned();
                let name = name.unwrap_or_else(|| entry.layer.to_string());
                file.count_read(name.len())?;
                let tags = &mut object.metadata_mut().tags;
                let _none = tags.insert(LAYER_TAG.to_owned(), name);
            }
        }
        objects.extend(read);
    }
    Ok(objects)
}

/// The names of the layers that objects were imported from, by number.
fn layer_names(strings: &[ParameterString]) -> HashMap<i16, String> {
    strings
        .iter()
        .filter(|string| string.kind == kind::IMPORT_LAYER)
        .filter_map(|string| {
            let (_, number) = string.fields().find(|(code, _)| *code == 'n')?;
            Some((number.trim().parse().ok()?, string.first().to_owned()))
        })
        .collect()
}

fn read_object(file: &OcdFile, position: u32) -> Result<FileObject> {
    let mut cursor = Cursor::new(file.bytes_from(position)?);
    let header = ObjectHeader::read_le(&mut cursor)?;
    // Both the coordinates and the text's units are 8 bytes.
    let size = u64::from(header.coord_count) + u64::from(header.text_length);
    file.count_read(usize::try_from(size.saturating_mul(8)).unwrap_or(usize::MAX))?;
    let coords = (0..header.coord_count)
        .map(|_| FileCoord::read_le(&mut cursor))
        .collect::<binrw::BinResult<Vec<_>>>()?;
    let units = (0..usize::from(header.text_length) * 4)
        .map(|_| u16::read_le(&mut cursor))
        .collect::<binrw::BinResult<Vec<_>>>()?;
    Ok(FileObject {
        header,
        coords,
        text: read_text(&units),
    })
}

/// Zero-terminated UTF-16 text, with OCAD's line breaks as `\n` and the
/// leading line break Mapper drops dropped too.
fn read_text(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    let text = String::from_utf16_lossy(&units[..end]);
    let text = text.strip_prefix("\r\n").unwrap_or(&text);
    text.replace("\r\n", "\n")
}

struct ObjectReader<'a> {
    symbols: &'a SymbolSet,
    numbers: &'a SymbolNumbers,
    warnings: &'a mut Warnings,
    index: usize,
}

impl<'a> ObjectReader<'a> {
    /// The object's symbol, if it has one the file defines.
    fn symbol(&mut self, number: i32) -> Option<SymbolRef<'a>> {
        match number {
            1.. => {
                let id = self.numbers.get(number);
                if id.is_none() {
                    self.warnings.add(Warning::UnknownSymbol(number));
                }
                self.symbols.get(id?)
            }
            -1 => None,
            _ => {
                self.warnings.map(Issue::GraphicObjects);
                None
            }
        }
    }

    /// The map objects `object` becomes: usually one, one per path for a
    /// line of several paths, none if it has no geometry.
    fn map_objects(&mut self, object: FileObject) -> Vec<MapObject> {
        let symbol = self.symbol(object.header.symbol);
        let object_type = match symbol.map(|symbol| symbol.symbol()) {
            Some(Symbol::Point(_)) => ObjectType::Point,
            Some(Symbol::Rectangle(_)) => ObjectType::Rectangle,
            Some(Symbol::Line(_) | Symbol::CombinedLine(_)) => ObjectType::Line,
            Some(Symbol::Area(_) | Symbol::CombinedArea(_)) => ObjectType::Area,
            Some(Symbol::Text(text)) if text.follows_path => ObjectType::LineText,
            Some(Symbol::Text(_)) => ObjectType::FormattedText,
            None => object.header.object_type,
        };
        let angle = radians(object.header.angle);
        let objects: Vec<MapObject> = match object_type {
            ObjectType::Point => object
                .coords
                .first()
                .map(|coord| {
                    let symbol = symbol.and_then(SymbolRef::as_point);
                    let mut point = PointObject::new(symbol, Point(coord.coord()));
                    point.rotation = angle;
                    point.into()
                })
                .into_iter()
                .collect(),
            ObjectType::Line => {
                let symbol = symbol.and_then(SymbolRef::as_line_path);
                read_rings(&object.coords)
                    .into_iter()
                    .map(|ring| LineObject::new(symbol, ring).into())
                    .collect()
            }
            ObjectType::Area => read_polygon(&object.coords)
                .map(|polygon| {
                    let symbol = symbol.and_then(SymbolRef::as_area_path);
                    let mut area = AreaObject::new(symbol, polygon);
                    area.pattern_rotation.rotation = angle;
                    area.into()
                })
                .into_iter()
                .collect(),
            // The corners are stored counter-clockwise from the bottom left.
            ObjectType::Rectangle => object
                .coords
                .first_chunk::<4>()
                .map(|corners| {
                    let symbol = symbol.and_then(SymbolRef::as_rectangle);
                    RectangleObject::from_corners(symbol, corners.map(FileCoord::coord)).into()
                })
                .into_iter()
                .collect(),
            ObjectType::UnformattedText | ObjectType::FormattedText | ObjectType::LineText => self
                .text(object, symbol, object_type == ObjectType::LineText)
                .into_iter()
                .collect(),
            ObjectType::None | ObjectType::Unknown(_) => {
                self.warnings.object(self.index, Issue::UnknownObjectType);
                return Vec::new();
            }
        };
        if objects.is_empty() {
            self.warnings
                .object(self.index, Issue::ObjectWithoutGeometry);
        }
        objects
    }

    /// A text object, along its first path or at a place. There, four
    /// coordinates are a box, counter-clockwise from the bottom left; otherwise
    /// the first is the anchor.
    fn text(
        &mut self,
        object: FileObject,
        symbol: Option<SymbolRef<'_>>,
        along_path: bool,
    ) -> Option<MapObject> {
        let (h_align, mut v_align) = symbol
            .and_then(|symbol| self.numbers.text_alignment.get(&symbol.id()).copied())
            .unwrap_or_default();
        let geometry = match object.coords.as_slice() {
            coords if along_path => {
                TextGeometry::Path(Box::new(read_rings(coords).into_iter().next()?))
            }
            [] => return None,
            [bottom_left, _, top_right, top_left] => {
                let bottom_left = bottom_left.coord();
                let top_right = top_right.coord();
                let top_left = top_left.coord();
                let distance = |a: Coord, b: Coord| (a - b).x.hypot((a - b).y);
                v_align = VerticalAlign::Top;
                TextGeometry::WrapBox(WrapBox {
                    anchor: (bottom_left + top_right) / 2.,
                    width: NonNegativeF64::clamped_from(distance(top_left, top_right)),
                    height: NonNegativeF64::clamped_from(distance(top_left, bottom_left)),
                })
            }
            coords => {
                if coords.len() != 5 {
                    self.warnings.object(self.index, Issue::TextCoordinates);
                }
                TextGeometry::SingleAnchor(coords[0].coord())
            }
        };
        let symbol = symbol.and_then(SymbolRef::as_text);
        let mut text = TextObject::new(symbol, geometry, object.text);
        text.h_align = h_align;
        text.v_align = v_align;
        if !along_path {
            text.rotation = radians(object.header.angle);
        }
        Some(text.into())
    }
}

mod write;

pub(super) use write::write_objects;
