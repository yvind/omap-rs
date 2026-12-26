use geo_types::Coord;

use crate::{Result, Transformable, utils::LocalTransform};

/// A 3×3 matrix stored in row-major order.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Matrix3x3(pub [f64; 9]);

/// How a template that is not georeferenced is placed on the map.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TemplateTransformations {
    /// Whether the active transform was calculated from the pass points.
    pub is_adjusted: bool,
    /// Whether the pass points have changed, so that the adjustment must be
    /// calculated again.
    pub is_adjustment_dirty: bool,
    /// The currently active transform (role="active").
    pub active_transform: TemplateTransform,
    /// The other (inactive) transform (role="other").
    pub other_transform: TemplateTransform,
    /// Pass-points used for adjustment.
    pub passpoints: Vec<PassPoint>,
    /// The 3×3 map-to-template matrix, row-major.
    pub map_to_template: Option<Matrix3x3>,
    /// The 3×3 template-to-map matrix, row-major.
    pub template_to_map: Option<Matrix3x3>,
    /// The 3×3 template-to-map matrix for the "other" transform, row-major.
    pub template_to_map_other: Option<Matrix3x3>,
}

/// The position, rotation, scale and shear of a template.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TemplateTransform {
    /// Template position in mm of paper.
    pub template_pos: Coord,
    /// Rotation in radians (positive = counter-clockwise).
    pub template_rotation: f64,
    /// Template scaling (< 1 shrinks).
    pub template_scale: Coord,
    /// Shear component (rare, usually 0).
    pub template_shear: f64,
}

impl Default for TemplateTransform {
    fn default() -> Self {
        Self {
            template_pos: Coord::zero(),
            template_rotation: 0.,
            template_scale: Coord { x: 1., y: 1. },
            template_shear: 0.,
        }
    }
}

/// A point the user moved to fit a template to the map. All three positions
/// are map coordinates.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PassPoint {
    /// Where the point was before the adjustment.
    pub src_coord: Coord,
    /// Where the point should be.
    pub dest_coord: Coord,
    /// Where the last adjustment put the point, or where it was dragged since.
    pub calculated_coord: Coord,
    /// Whether [`Self::calculated_coord`] is up to date with the other two.
    pub is_calculated: bool,
}

impl PassPoint {
    /// The distance between where the adjustment put the point and where it
    /// should be, or `None` if not [calculated](Self::is_calculated).
    pub fn error(&self) -> Option<f64> {
        let diff = self.calculated_coord - self.dest_coord;
        self.is_calculated.then(|| diff.x.hypot(diff.y))
    }
}

impl Transformable for TemplateTransformations {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.active_transform.try_transform(&transform)?;
        self.other_transform.try_transform(&transform)?;
        self.passpoints.try_transform(transform)?;

        self.map_to_template = None;
        self.template_to_map = None;
        self.template_to_map_other = None;
        self.is_adjustment_dirty = true;
        Ok(())
    }
}

impl TemplateTransform {
    /// Applies the linear part of `local` before the rotation, and splits the
    /// product into a rotation and a symmetric matrix of scale and shear again,
    /// as Mapper does.
    fn apply(&mut self, local: &LocalTransform) {
        let (sin, cos) = self.template_rotation.sin_cos();
        // The file's y-axes point down, so the shear has the opposite sign here.
        let (scale, shear) = (self.template_scale, -self.template_shear);
        let transform = |c: Coord| local.x_axis * c.x + local.y_axis * c.y;
        let x = transform(Coord {
            x: cos * scale.x - sin * shear,
            y: sin * scale.x + cos * shear,
        });
        let y = transform(Coord {
            x: cos * shear - sin * scale.y,
            y: sin * shear + cos * scale.y,
        });

        let size = x.x.hypot(x.y) + y.x.hypot(y.y);
        let (opposite, adjacent) = (x.y - y.x, x.x + y.y);
        self.template_rotation = if opposite.hypot(adjacent) > 1e-9 * size {
            opposite.atan2(adjacent)
        } else {
            // Mirrored without stretching: every rotation will do. Take the one
            // without shear.
            x.y.atan2(x.x)
        };
        let (sin, cos) = self.template_rotation.sin_cos();
        self.template_scale = Coord {
            x: cos * x.x + sin * x.y,
            y: cos * y.y - sin * y.x,
        };
        let shear = cos * y.x + sin * y.y;
        self.template_shear = if shear.abs() > 1e-9 * size {
            -shear
        } else {
            0.
        };
        self.template_pos = local.position;
    }
}

impl Transformable for TemplateTransform {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.apply(&LocalTransform::try_at(self.template_pos, transform)?);
        Ok(())
    }
}

impl Transformable for PassPoint {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.src_coord.try_transform(&transform)?;
        self.dest_coord.try_transform(&transform)?;
        self.calculated_coord.try_transform(transform)
    }
}
