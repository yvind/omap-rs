use geo_types::Coord;

use crate::{
    NonNegativeF64, Result, Transformable, objects::ObjectMetadata, symbols::RectangleSymbolId,
};

/// A rectangle placed on the map.
///
/// It is kept as its corners, so that moving it is exact. A transform that is
/// not the same in every direction makes it another shape.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RectangleObject {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ObjectMetadata::is_empty")
    )]
    /// The tags of the object, and what else few objects have.
    pub metadata: ObjectMetadata,
    /// The rectangle symbol used to render this object.
    pub symbol: Option<RectangleSymbolId>,
    /// The bottom left, bottom right, top right and top left corners, as the
    /// text in the rectangle is read, in mm of paper.
    pub corners: [Coord; 4],
}

impl RectangleObject {
    /// A rectangle by its bottom left corner, its size in mm and its rotation
    /// around that corner in radians.
    pub fn new(
        symbol: Option<RectangleSymbolId>,
        bottom_left: Coord,
        width: NonNegativeF64,
        height: NonNegativeF64,
        rotation: f64,
    ) -> Self {
        let (sin, cos) = rotation.sin_cos();
        let right = Coord { x: cos, y: sin } * width.get();
        let up = Coord { x: -sin, y: cos } * height.get();
        Self::from_corners(
            symbol,
            [
                bottom_left,
                bottom_left + right,
                bottom_left + right + up,
                bottom_left + up,
            ],
        )
    }

    /// A rectangle by its corners, see [`Self::corners`].
    pub fn from_corners(symbol: Option<RectangleSymbolId>, corners: [Coord; 4]) -> Self {
        Self {
            metadata: ObjectMetadata::default(),
            symbol,
            corners,
        }
    }

    /// The rotation in radians, by the bottom side.
    pub fn rotation(&self) -> f64 {
        let [bottom_left, bottom_right, ..] = self.corners;
        let side = bottom_right - bottom_left;
        side.y.atan2(side.x)
    }
}

impl Transformable for RectangleObject {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        let before = self.corners;
        self.corners.try_transform(transform)?;
        if turns_left(before) != turns_left(self.corners) {
            // Mirrored. Exchange left and right, or if the text would be upside
            // down then, top and bottom.
            let [a, b, c, d] = self.corners;
            let is_turned = (before[1].x - before[0].x) * (a.x - b.x) < 0.;
            self.corners = if is_turned {
                [d, c, b, a]
            } else {
                [b, a, d, c]
            };
        }
        Ok(())
    }
}

/// Whether the corners go counter-clockwise.
fn turns_left([a, b, _, d]: [Coord; 4]) -> bool {
    let (along, up) = (b - a, d - a);
    along.x * up.y >= along.y * up.x
}

#[cfg(test)]
mod tests {
    use crate::Transformable as _;
    use geo_types::{Coord, coord};

    use super::RectangleObject;
    use crate::NonNegativeF64;

    #[test]
    fn a_mirrored_rectangle_stays_readable() {
        let new = |x: f64, y: f64| {
            let size = NonNegativeF64::clamped_from;
            RectangleObject::new(None, Coord { x, y }, size(3.), size(2.), 0.)
        };
        let mut sideways = new(1., 1.);
        sideways.transform(|c| coord! { x: -c.x, y: c.y });
        assert_eq!(sideways, new(-4., 1.));
        let mut upended = new(1., 1.);
        upended.transform(|c| coord! { x: c.x, y: -c.y });
        assert_eq!(upended, new(1., -3.));

        let mut turned = new(0., 0.);
        turned.transform(|c| coord! { x: -c.y, y: c.x });
        assert!((turned.rotation() - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }
}
