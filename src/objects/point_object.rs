#[cfg(feature = "serde")]
use crate::utils::is_default;
use geo_types::{Coord, Point};

use crate::{Result, Transformable, objects::Tags, symbols::PointSymbolId, utils::LocalTransform};

/// A point object placed at a single location on the map.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PointObject {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Tags::is_empty")
    )]
    /// The tags of the object.
    pub tags: Tags,
    /// Rotation of the symbol in radians.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub rotation: f64,
    /// The point symbol used to render this object.
    pub symbol: Option<PointSymbolId>,
    /// Where the object is, in mm of paper.
    pub geometry: Point,
}

impl PointObject {
    /// Create a new point object with the given symbol and position.
    pub fn new(symbol: Option<PointSymbolId>, geometry: Point) -> Self {
        Self {
            tags: Tags::default(),
            rotation: 0.0,
            symbol,
            geometry,
        }
    }
}

impl Transformable for PointObject {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        let local = LocalTransform::try_at(self.geometry.0, transform)?;
        self.geometry.0 = local.position;
        self.rotation = local.rotate(self.rotation);
        Ok(())
    }
}
