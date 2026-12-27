use super::{AreaObject, LineObject, ObjectMetadata, PointObject, RectangleObject, TextObject};
use crate::{Result, Transformable, symbols::SymbolId};
use geo_types::Coord;

/// A map object that can be a point, line, area, text or rectangle.
#[derive(Debug, Clone, PartialEq)]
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
    /// A rectangle.
    Rectangle(RectangleObject),
}

impl MapObject {
    /// The symbol this object is rendered with, if it has one.
    pub fn symbol(&self) -> Option<SymbolId> {
        match self {
            Self::Point(object) => object.symbol.map(Into::into),
            Self::Line(object) => object.symbol.map(Into::into),
            Self::Area(object) => object.symbol.map(Into::into),
            Self::Text(object) => object.symbol.map(Into::into),
            Self::Rectangle(object) => object.symbol.map(Into::into),
        }
    }

    /// The tags of the object, and what else few objects have.
    pub fn metadata(&self) -> &ObjectMetadata {
        match self {
            Self::Point(object) => &object.metadata,
            Self::Line(object) => &object.metadata,
            Self::Area(object) => &object.metadata,
            Self::Text(object) => &object.metadata,
            Self::Rectangle(object) => &object.metadata,
        }
    }

    /// The tags of the object, and what else few objects have, to change.
    pub fn metadata_mut(&mut self) -> &mut ObjectMetadata {
        match self {
            Self::Point(object) => &mut object.metadata,
            Self::Line(object) => &mut object.metadata,
            Self::Area(object) => &mut object.metadata,
            Self::Text(object) => &mut object.metadata,
            Self::Rectangle(object) => &mut object.metadata,
        }
    }
}

impl Transformable for MapObject {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        match self {
            Self::Point(object) => object.try_transform(transform),
            Self::Line(object) => object.try_transform(transform),
            Self::Area(object) => object.try_transform(transform),
            Self::Text(object) => object.try_transform(transform),
            Self::Rectangle(object) => object.try_transform(transform),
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

impl From<RectangleObject> for MapObject {
    fn from(value: RectangleObject) -> Self {
        Self::Rectangle(value)
    }
}

#[cfg(test)]
mod tests {
    use crate::Transformable as _;
    use std::f64::consts::FRAC_PI_2;

    use geo_types::{LineString, Point, Polygon, coord};

    use super::MapObject;
    use crate::{
        Result,
        objects::{AreaObject, PointObject, TextGeometry, TextObject},
    };

    /// A map can have very many objects.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn an_object_is_no_larger_than_an_area() {
        assert_eq!(size_of::<MapObject>(), 112);
    }

    #[test]
    fn mirrored_text_along_a_path_stays_on_the_mirrored_side() {
        let path = |sign: f64| LineString::from(vec![(0., sign), (5., 2. * sign)]);
        let geometry = |sign| TextGeometry::Path(Box::new(path(sign).into()));
        let mut text = TextObject::new(None, geometry(1.), "text");
        text.v_align = crate::objects::VerticalAlign::Top;
        text.transform(|coord| coord! { x: coord.x, y: -coord.y });
        assert_eq!(text.geometry, geometry(-1.));
        assert_eq!(text.v_align, crate::objects::VerticalAlign::Bottom);
    }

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
