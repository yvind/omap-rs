use geo_types::Coord;

use super::{BezierPath, ObjectMetadata};
use crate::{Transformable, symbols::LinePathSymbolId};

/// A line object whose geometry retains straight and cubic segments.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LineObject {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ObjectMetadata::is_empty")
    )]
    /// The tags of the object, and what else few objects have.
    pub metadata: ObjectMetadata,
    /// The line or combined-line symbol used to render this object.
    pub symbol: Option<LinePathSymbolId>,
    /// Where the object is, in mm of paper.
    pub geometry: BezierPath,
}

impl LineObject {
    /// Create a line object from a Bézier path, flattened path, or line string.
    pub fn new(symbol: Option<LinePathSymbolId>, geometry: impl Into<BezierPath>) -> Self {
        Self {
            metadata: ObjectMetadata::default(),
            symbol,
            geometry: geometry.into(),
        }
    }

    /// Reverse the path while keeping marks attached to their vertices.
    pub fn reverse(&mut self) {
        self.geometry.reverse();
    }
}

impl Transformable for LineObject {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.geometry.try_transform(transform)
    }
}
