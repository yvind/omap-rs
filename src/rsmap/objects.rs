//! The lines of objects.

use std::num::NonZeroU32;

use serde::de::Error as _;
use serde::{Deserialize, Serialize};

use super::path::{Marks, Paths, Xy, coord, is_finite, xy};
use super::{Error, Record, Result};
use crate::{
    NonNegativeF64, Omap,
    collection::Collection,
    objects::{
        AreaObject, BezierPolygon, HorizontalAlign, LineObject, MapObject, PatternRotation, Placed,
        PointObject, RectangleObject, Tags, TextGeometry, TextObject, VerticalAlign, WrapBox,
    },
    symbols::SymbolId,
    utils::is_default,
    warning::{Issue, Warnings},
};

/// The two numbers of an object, see [`crate::objects::ObjectId`].
type Number = [u32; 2];

/// Defines what the line of a kind of object has: what every object does, and its
/// own.
macro_rules! object_lines {
    ($($name:ident { $($(#[$meta:meta])* $field:ident: $type:ty,)+ })+) => {$(
        #[derive(Serialize, Deserialize)]
        pub(super) struct $name {
            id: Number,
            part: NonZeroU32,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            symbol: Option<NonZeroU32>,
            #[serde(default, skip_serializing_if = "Tags::is_empty")]
            tags: Tags,
            $($(#[$meta])* $field: $type,)+
        }

        impl $name {
            /// The object, given what is its own.
            fn found(
                self,
                object: impl FnOnce(Self) -> crate::Result<MapObject>,
            ) -> serde_json::Result<Found> {
                let (id, part, symbol) = (self.id, self.part, self.symbol);
                let object = object(self).map_err(serde_json::Error::custom)?;
                Ok(Found { id, part, symbol, object, is_open: false })
            }
        }
    )+};
}

object_lines! {
    Point {
        at: Xy,
        // Angles are in radians.
        #[serde(default, skip_serializing_if = "is_default")]
        rotation: f64,
    }

    Line {
        path: String,
        #[serde(default, skip_serializing_if = "Marks::is_empty")]
        marks: Marks,
    }

    Area {
        // The outline, then the holes.
        path: String,
        #[serde(default, skip_serializing_if = "Marks::is_empty")]
        marks: Marks,
        #[serde(default, skip_serializing_if = "is_default")]
        pattern_rotation: f64,
        #[serde(default, skip_serializing_if = "is_default")]
        pattern_origin: Xy,
    }

    Text {
        text: String,
        place: Place,
        #[serde(default, skip_serializing_if = "is_default")]
        h_align: HorizontalAlign,
        #[serde(default, skip_serializing_if = "is_default")]
        v_align: VerticalAlign,
        #[serde(default, skip_serializing_if = "is_default")]
        rotation: f64,
    }

    Rectangle {
        corners: [Xy; 4],
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Place {
    At(Xy),
    Box {
        at: Xy,
        width: NonNegativeF64,
        height: NonNegativeF64,
    },
    Along(Paths),
}

/// Whether every number of `object` is finite.
fn has_finite_numbers(object: &MapObject) -> bool {
    let are_finite = |numbers: &[f64]| numbers.iter().all(|number| number.is_finite());
    match object {
        MapObject::Point(point) => are_finite(&xy(point.geometry.0)) && point.rotation.is_finite(),
        MapObject::Line(line) => is_finite(&line.geometry),
        MapObject::Area(area) => {
            area.geometry.rings().all(is_finite)
                && are_finite(&xy(area.pattern_rotation.coord))
                && area.pattern_rotation.rotation.is_finite()
        }
        MapObject::Text(text) => {
            text.rotation.is_finite()
                && match &text.geometry {
                    TextGeometry::SingleAnchor(at) => are_finite(&xy(*at)),
                    TextGeometry::WrapBox(wrap) => {
                        are_finite(&xy(wrap.anchor))
                            && are_finite(&[wrap.width.get(), wrap.height.get()])
                    }
                    TextGeometry::Path(path) => is_finite(path),
                }
        }
        MapObject::Rectangle(rectangle) => rectangle
            .corners
            .iter()
            .all(|corner| are_finite(&xy(*corner))),
    }
}

/// The line of an object.
pub(super) fn to_record(id: Number, placed: &Placed) -> Result<Record> {
    let object = &*placed.object;
    if !has_finite_numbers(object) {
        return Err(Error::NotFinite);
    }
    let part = Collection::number(placed.part);
    let symbol = object.symbol().map(Collection::number);
    let tags = object.tags().clone();
    Ok(match object {
        MapObject::Point(point) => Record::Point(Point {
            id,
            part,
            symbol,
            tags,
            at: xy(point.geometry.0),
            rotation: point.rotation,
        }),
        MapObject::Line(line) => {
            let Paths { path, marks } = Paths::of([&line.geometry]);
            Record::Line(Line {
                id,
                part,
                symbol,
                tags,
                path,
                marks,
            })
        }
        MapObject::Area(area) => {
            let Paths { path, marks } = Paths::of(area.geometry.rings());
            Record::Area(Area {
                id,
                part,
                symbol,
                tags,
                path,
                marks,
                pattern_rotation: area.pattern_rotation.rotation,
                pattern_origin: xy(area.pattern_rotation.coord),
            })
        }
        MapObject::Text(text) => Record::Text(Text {
            id,
            part,
            symbol,
            tags,
            text: text.text.clone(),
            place: match &text.geometry {
                TextGeometry::SingleAnchor(at) => Place::At(xy(*at)),
                TextGeometry::WrapBox(wrap) => Place::Box {
                    at: xy(wrap.anchor),
                    width: wrap.width,
                    height: wrap.height,
                },
                TextGeometry::Path(path) => Place::Along(Paths::of([&**path])),
            },
            h_align: text.h_align,
            v_align: text.v_align,
            rotation: text.rotation,
        }),
        MapObject::Rectangle(rectangle) => Record::Rectangle(Rectangle {
            id,
            part,
            symbol,
            tags,
            corners: rectangle.corners.map(xy),
        }),
    })
}

/// An object read before all of the symbols are.
pub(super) struct Found {
    id: Number,
    part: NonZeroU32,
    symbol: Option<NonZeroU32>,
    /// Without its symbol.
    object: MapObject,
    /// Whether it is an area that the file leaves open.
    is_open: bool,
}

pub(super) fn point(line: Point) -> serde_json::Result<Found> {
    line.found(|line| {
        Ok(MapObject::Point(PointObject {
            tags: line.tags,
            rotation: line.rotation,
            symbol: None,
            geometry: coord(line.at).into(),
        }))
    })
}

pub(super) fn line(line: Line) -> serde_json::Result<Found> {
    line.found(|line| {
        let (path, marks) = (line.path, line.marks);
        Ok(MapObject::Line(LineObject {
            tags: line.tags,
            symbol: None,
            geometry: Paths { path, marks }.into_path()?,
        }))
    })
}

pub(super) fn area(line: Area) -> serde_json::Result<Found> {
    let mut is_open = false;
    let found = line.found(|line| {
        let (path, marks) = (line.path, line.marks);
        let rings = Paths { path, marks }.into_paths()?;
        is_open = rings
            .iter()
            .any(|ring| !ring.is_closed() && !ring.is_empty());
        Ok(MapObject::Area(AreaObject {
            tags: line.tags,
            pattern_rotation: PatternRotation {
                rotation: line.pattern_rotation,
                coord: coord(line.pattern_origin),
            },
            symbol: None,
            geometry: BezierPolygon::from_rings(rings),
        }))
    })?;
    Ok(Found { is_open, ..found })
}

pub(super) fn text(line: Text) -> serde_json::Result<Found> {
    line.found(|line| {
        Ok(MapObject::Text(TextObject {
            tags: line.tags,
            symbol: None,
            geometry: match line.place {
                Place::At(at) => TextGeometry::SingleAnchor(coord(at)),
                Place::Box { at, width, height } => TextGeometry::WrapBox(WrapBox {
                    anchor: coord(at),
                    width,
                    height,
                }),
                Place::Along(path) => TextGeometry::Path(Box::new(path.into_path()?)),
            },
            text: line.text,
            h_align: line.h_align,
            v_align: line.v_align,
            rotation: line.rotation,
        }))
    })
}

pub(super) fn rectangle(line: Rectangle) -> serde_json::Result<Found> {
    line.found(|line| {
        Ok(MapObject::Rectangle(RectangleObject {
            tags: line.tags,
            symbol: None,
            corners: line.corners.map(coord),
        }))
    })
}

/// Gives `object` this symbol of the map. Returns whether it is of its kind.
fn set_symbol(map: &Omap, object: &mut MapObject, symbol: SymbolId) -> bool {
    macro_rules! narrow {
        ($object:expr) => {{
            $object.symbol = map.symbol_set.narrow(symbol);
            $object.symbol.is_some()
        }};
    }
    match object {
        MapObject::Point(object) => narrow!(object),
        MapObject::Line(object) => narrow!(object),
        MapObject::Area(object) => narrow!(object),
        MapObject::Text(object) => narrow!(object),
        MapObject::Rectangle(object) => narrow!(object),
    }
}

/// Adds the objects to `map`, which has everything else.
pub(super) fn add(map: &mut Omap, found: Vec<Found>, warnings: &mut Warnings) {
    let mut repeated = Vec::new();
    for (index, mut found) in found.into_iter().enumerate() {
        if let Some(symbol) = found.symbol {
            let symbol = map.symbol_set.symbols.id(symbol);
            if !set_symbol(map, &mut found.object, symbol) {
                warnings.object(index, Issue::MissingSymbol);
            }
        }
        if found.is_open {
            warnings.object(index, Issue::OpenArea);
        }
        let mut part = map.parts.parts.id(found.part);
        if !map.parts.contains(part) {
            warnings.object(index, Issue::MissingPart);
            part = map.parts.first().id();
        }
        if let Err(object) = map.objects.add_numbered(found.id, part, found.object) {
            warnings.object(index, Issue::SameObjectTwice);
            repeated.push((part, object));
        }
    }
    // Last, so that none gets the number of one still to come.
    for (part, object) in repeated {
        map.objects.add(part, object);
    }
}
