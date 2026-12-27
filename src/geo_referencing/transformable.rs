use std::convert::Infallible;

use geo_types::{Coord, LineString, Point, Polygon};
use linestring2bezier::{BezierSegment, BezierString};

/// Something with coordinates that can be mapped to new ones, such as a
/// geometry, an object or a template. [`crate::geo_referencing::MapTransform`]
/// converts them between map, projected and WGS84 coordinates.
///
/// What cannot follow a transform exactly, such as a text or a point symbol, is
/// moved and turned. If `transform` mirrors, a text stays readable, and the
/// direction a point symbol faces is mirrored.
pub trait Transformable {
    /// Map every coordinate through `transform`.
    ///
    /// Equal input coordinates should map to equal output coordinates, so a
    /// path stays connected.
    fn transform(&mut self, transform: impl Fn(Coord) -> Coord) {
        match self.try_transform(|coord| Ok::<_, Infallible>(transform(coord))) {
            Ok(()) => (),
            Err(never) => match never {},
        }
    }

    /// Map every coordinate through `transform`, stopping at the first error.
    ///
    /// # Errors
    ///
    /// Returns the first error `transform` produces. Some of the coordinates may
    /// then be transformed; [`crate::Omap::try_transform`] changes all or none.
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E>;
}

impl<T: Transformable> Transformable for [T] {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.iter_mut()
            .try_for_each(|item| item.try_transform(&transform))
    }
}

impl Transformable for Coord {
    fn try_transform<E>(&mut self, transform: impl Fn(Self) -> Result<Self, E>) -> Result<(), E> {
        *self = transform(*self)?;
        Ok(())
    }
}

impl Transformable for Point {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.0.try_transform(transform)
    }
}

impl Transformable for LineString {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.0.try_transform(transform)
    }
}

impl Transformable for Polygon {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.try_exterior_mut(|ring| ring.try_transform(&transform))?;
        self.try_interiors_mut(|rings| rings.try_transform(&transform))
    }
}

/// Every endpoint and Bézier handle is transformed.
impl Transformable for BezierString {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        for segment in self.segments_mut() {
            match segment {
                BezierSegment::Bezier(curve) => {
                    for coord in [
                        &mut curve.start,
                        &mut curve.handle1,
                        &mut curve.handle2,
                        &mut curve.end,
                    ] {
                        coord.try_transform(&transform)?;
                    }
                }
                BezierSegment::Line(line) => {
                    line.start.try_transform(&transform)?;
                    line.end.try_transform(&transform)?;
                }
            }
        }
        Ok(())
    }
}
