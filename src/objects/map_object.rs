use super::{AreaObject, LineObject, PointObject, TextObject};
use crate::symbols::SymbolId;

use std::collections::HashMap;

/// A map object that can be a point, line, area, or text.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MapObject {
    /// A point object.
    Point(PointObject),
    /// A line object.
    Line(LineObject),
    /// An area object.
    Area(AreaObject),
    /// A text object.
    Text(TextObject),
}

impl MapObject {
    /// The symbol this object is rendered with, or `None` for the format's
    /// unknown-symbol sentinel.
    pub fn symbol(&self) -> Option<SymbolId> {
        match self {
            Self::Point(object) => object.symbol.map(Into::into),
            Self::Line(object) => object.symbol.map(Into::into),
            Self::Area(object) => object.symbol.map(Into::into),
            Self::Text(object) => object.symbol.map(Into::into),
        }
    }

    /// Get the tags of the object
    pub fn tags(&self) -> &HashMap<String, String> {
        match self {
            Self::Point(o) => o.tags(),
            Self::Line(o) => o.tags(),
            Self::Area(o) => o.tags(),
            Self::Text(o) => o.tags(),
        }
    }

    /// Get mutable tags of the object
    pub fn tags_mut(&mut self) -> &mut HashMap<String, String> {
        match self {
            Self::Point(o) => o.tags_mut(),
            Self::Line(o) => o.tags_mut(),
            Self::Area(o) => o.tags_mut(),
            Self::Text(o) => o.tags_mut(),
        }
    }

    pub(crate) fn geometry_is_empty(&self) -> bool {
        match self {
            Self::Line(object) => object.geometry_is_empty(),
            Self::Area(object) => object.geometry_is_empty(),
            Self::Point(_) | Self::Text(_) => false,
        }
    }

    /// Transform this object, preserving Bézier control points for line and
    /// area objects.
    pub fn transform<F>(&mut self, transform: F)
    where
        F: Fn(geo_types::Coord) -> geo_types::Coord,
    {
        match self {
            Self::Point(object) => object.transform(transform),
            Self::Line(object) => object.transform(transform),
            Self::Area(object) => object.transform(transform),
            Self::Text(object) => object.transform(transform),
        }
    }

    /// Try to transform this object, preserving Bézier control points for line
    /// and area objects.
    ///
    /// # Errors
    ///
    /// Returns any error produced while transforming the object. The object is
    /// unchanged on failure.
    pub fn try_transform<E, F>(&mut self, transform: F) -> Result<(), E>
    where
        F: Fn(geo_types::Coord) -> Result<geo_types::Coord, E>,
    {
        match self {
            Self::Point(object) => object.try_transform(transform),
            Self::Line(object) => object.try_transform(transform),
            Self::Area(object) => object.try_transform(transform),
            Self::Text(object) => object.try_transform(transform),
        }
    }
}

impl From<AreaObject> for MapObject {
    fn from(value: AreaObject) -> Self {
        Self::Area(value)
    }
}

impl From<LineObject> for MapObject {
    fn from(value: LineObject) -> Self {
        Self::Line(value)
    }
}

impl From<PointObject> for MapObject {
    fn from(value: PointObject) -> Self {
        Self::Point(value)
    }
}

impl From<TextObject> for MapObject {
    fn from(value: TextObject) -> Self {
        Self::Text(value)
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use geo_types::{LineString, Point, Polygon, coord};

    use super::MapObject;
    use crate::{
        Result,
        objects::{AreaObject, PointObject, TextGeometry, TextObject},
    };

    #[test]
    fn rotatable_objects_follow_transform_rotation() -> Result<()> {
        let transform = |coord: geo_types::Coord| coord! { x: -coord.y + 10., y: coord.x - 5. };

        let mut point = PointObject::new(None, Point::new(1., 2.));
        point.rotation = 0.1;
        let mut point = MapObject::Point(point);
        point.transform(transform);
        let MapObject::Point(point) = point else {
            return Err(crate::Error::ObjectError);
        };
        assert!((point.rotation - (0.1 + FRAC_PI_2)).abs() < 1e-12);

        let mut text = TextObject::new(
            None,
            TextGeometry::SingleAnchor(coord! { x: 1., y: 2. }),
            String::new(),
        );
        text.rotation = -0.2;
        let mut text = MapObject::Text(text);
        text.transform(transform);
        let MapObject::Text(text) = text else {
            return Err(crate::Error::ObjectError);
        };
        assert!((text.rotation - (-0.2 + FRAC_PI_2)).abs() < 1e-12);

        let ring = LineString::from(vec![
            coord! { x: 0., y: 0. },
            coord! { x: 1., y: 0. },
            coord! { x: 0., y: 1. },
            coord! { x: 0., y: 0. },
        ]);
        let mut area = AreaObject::new(None, Polygon::new(ring, Vec::new()));
        area.pattern_rotation.coord = coord! { x: 1., y: 2. };
        area.pattern_rotation.rotation = 0.3;
        let mut area = MapObject::Area(area);
        area.transform(transform);
        let MapObject::Area(area) = area else {
            return Err(crate::Error::ObjectError);
        };
        assert!((area.pattern_rotation.rotation - (0.3 + FRAC_PI_2)).abs() < 1e-12);

        Ok(())
    }
}
