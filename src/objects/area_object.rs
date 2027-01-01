#[cfg(feature = "serde")]
use crate::utils::is_default;
use geo_types::{Coord, Polygon};

#[cfg(doc)]
use super::VirtualGap;
use super::{BezierPath, Tags};
use crate::{
    Error, NonNegativeF64, Result, Transformable, symbols::AreaPathSymbolId, utils::LocalTransform,
};

/// A polygon whose exterior and interior rings retain straight and cubic
/// Bézier segments and the marks of their vertices.
///
/// Every ring is closed. One that is open in a file is closed with a straight
/// segment that is a [`VirtualGap`], so that the outline of a combined symbol is still
/// not drawn between its ends.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct BezierPolygon {
    /// The polygon's exterior ring.
    pub(crate) exterior: BezierPath,
    /// The polygon's interior rings.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub(crate) interiors: Vec<BezierPath>,
}

impl BezierPolygon {
    /// Construct a polygon, closing every nonempty ring with a straight segment.
    ///
    /// # Errors
    ///
    /// Returns an error when a path is invalid.
    pub fn new(mut exterior: BezierPath, mut interiors: Vec<BezierPath>) -> Result<Self> {
        exterior.validate()?;
        exterior.close();
        interiors.retain(|ring| !ring.is_empty());
        for ring in &mut interiors {
            ring.validate()?;
            ring.close();
        }
        Ok(Self {
            exterior,
            interiors,
        })
    }

    /// The polygon with `rings`, the exterior first. Open ones are closed with a gap,
    /// and empty interior ones left out.
    #[cfg(any(feature = "serde", feature = "xml"))]
    pub(crate) fn from_rings(rings: impl IntoIterator<Item = BezierPath>) -> Self {
        let mut rings = rings.into_iter().map(|mut ring| {
            ring.close_with_gap();
            ring
        });
        Self {
            exterior: rings.next().unwrap_or_else(BezierPath::empty),
            interiors: rings.filter(|ring| !ring.is_empty()).collect(),
        }
    }

    /// Construct an empty polygon.
    pub fn empty() -> Self {
        Self {
            exterior: BezierPath::empty(),
            interiors: Vec::new(),
        }
    }

    /// Fit smooth Bézier paths to every ring within `allowed_error`.
    ///
    /// No fitted vertex is marked.
    /// Empty interior rings are omitted, and an empty exterior produces an
    /// empty polygon.
    ///
    /// Unlike [`From<Polygon>`], which preserves every input segment as a
    /// straight line, this method may replace several input segments with one
    /// cubic Bézier segment.
    ///
    /// # Errors
    ///
    /// Returns an error when a nonempty ring contains fewer than two
    /// coordinates or `allowed_error` is too small for fitting.
    pub fn fit_polygon(polygon: Polygon, allowed_error: NonNegativeF64) -> Result<Self> {
        let (exterior, interiors) = polygon.into_inner();
        let exterior = if exterior.0.is_empty() {
            BezierPath::empty()
        } else {
            BezierPath::fit_line_string(exterior, allowed_error)?
        };
        let interiors = interiors
            .into_iter()
            .filter(|ring| !ring.0.is_empty())
            .map(|ring| BezierPath::fit_line_string(ring, allowed_error))
            .collect::<Result<Vec<_>>>()?;
        Self::new(exterior, interiors)
    }

    /// Get the exterior ring.
    pub fn exterior(&self) -> &BezierPath {
        &self.exterior
    }

    /// Get the interior rings.
    pub fn interiors(&self) -> &[BezierPath] {
        &self.interiors
    }

    /// Get mutable access to the exterior ring. It must stay closed.
    pub fn exterior_mut(&mut self) -> &mut BezierPath {
        &mut self.exterior
    }

    /// Get mutable access to the interior rings. They must stay closed.
    pub fn interiors_mut(&mut self) -> &mut [BezierPath] {
        &mut self.interiors
    }

    /// Consume the polygon and return its rings.
    pub fn into_parts(self) -> (BezierPath, Vec<BezierPath>) {
        (self.exterior, self.interiors)
    }

    /// Return whether the exterior ring is empty.
    pub fn is_empty(&self) -> bool {
        self.exterior.is_empty()
    }

    /// The polygon with its curves replaced by straight segments, at most
    /// `allowed_error` from them. Marks are kept.
    ///
    /// # Errors
    ///
    /// Returns an error when a tolerance is too small or a ring is invalid.
    pub fn flatten(&self, allowed_error: NonNegativeF64) -> Result<Self> {
        let flatten = |ring: &BezierPath| ring.flatten(allowed_error);
        Ok(Self {
            exterior: flatten(&self.exterior)?,
            interiors: self.interiors.iter().map(flatten).collect::<Result<_>>()?,
        })
    }

    /// The area that is filled, with its curves replaced by straight segments,
    /// at most `allowed_error` from them.
    ///
    /// # Errors
    ///
    /// Returns an error when the tolerance is too small.
    pub fn to_polygon(&self, allowed_error: NonNegativeF64) -> Result<Polygon> {
        let flatten = |ring: &BezierPath| ring.to_line_string(allowed_error);
        let interiors = self.interiors.iter().map(flatten);
        Ok(Polygon::new(
            flatten(&self.exterior)?,
            interiors.collect::<Result<_>>()?,
        ))
    }

    /// Reverse the winding order of every ring.
    pub fn reverse(&mut self) {
        self.exterior.reverse();
        for ring in &mut self.interiors {
            ring.reverse();
        }
    }

    /// Every ring, the exterior first.
    pub fn rings(&self) -> impl Iterator<Item = &BezierPath> {
        std::iter::once(&self.exterior).chain(&self.interiors)
    }

    /// Validate the metadata of every ring, and that it is closed.
    ///
    /// # Errors
    ///
    /// Returns an error when a path is invalid, or open and not empty.
    pub fn validate(&self) -> Result<()> {
        self.rings().try_for_each(|ring| {
            if !ring.is_closed() && !ring.is_empty() {
                return Err(Error::InvalidBezierPath);
            }
            ring.validate()
        })
    }
}

/// Open rings are closed with a gap.
#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for BezierPolygon {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Fields {
            exterior: BezierPath,
            #[serde(default)]
            interiors: Vec<BezierPath>,
        }
        let rings = Fields::deserialize(deserializer)?;
        let exterior = std::iter::once(rings.exterior);
        Ok(Self::from_rings(exterior.chain(rings.interiors)))
    }
}

/// Every ring is transformed; topology and marks are kept.
impl Transformable for BezierPolygon {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.exterior.try_transform(&transform)?;
        self.interiors.try_transform(transform)
    }
}

impl From<Polygon> for BezierPolygon {
    fn from(polygon: Polygon) -> Self {
        let (exterior, interiors) = polygon.into_inner();
        Self {
            exterior: exterior.into(),
            interiors: interiors.into_iter().map(BezierPath::from).collect(),
        }
    }
}

/// A fill pattern rotation and origin.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PatternRotation {
    /// Rotation of the fill pattern in radians.
    pub rotation: f64,
    /// Origin coordinate for the pattern.
    pub coord: Coord,
}

impl Transformable for PatternRotation {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        let local = LocalTransform::try_at(self.coord, transform)?;
        self.coord = local.position;
        self.rotation = local.rotate(self.rotation);
        Ok(())
    }
}

/// An area object whose geometry retains straight and cubic rings.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AreaObject {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Tags::is_empty")
    )]
    /// The tags of the object.
    pub tags: Tags,
    /// The fill-pattern rotation and origin.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub pattern_rotation: PatternRotation,
    /// The area or combined-area symbol used to render this object.
    pub symbol: Option<AreaPathSymbolId>,
    /// Where the object is, in mm of paper.
    pub geometry: BezierPolygon,
}

impl AreaObject {
    /// Create an area object from a Bézier or `geo_types` polygon.
    pub fn new(symbol: Option<AreaPathSymbolId>, geometry: impl Into<BezierPolygon>) -> Self {
        Self {
            tags: Tags::default(),
            pattern_rotation: PatternRotation::default(),
            symbol,
            geometry: geometry.into(),
        }
    }

    /// Reverse the winding order of every ring.
    pub fn reverse(&mut self) {
        self.geometry.reverse();
    }
}

impl Transformable for AreaObject {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        self.pattern_rotation.try_transform(&transform)?;
        self.geometry.try_transform(transform)
    }
}

#[cfg(test)]
mod tests {
    use geo_types::{LineString, Polygon};

    use super::{AreaObject, BezierPolygon};
    use crate::{NonNegativeF64, Result, objects::BezierSegment};

    #[test]
    fn fitted_polygon_can_construct_area_object() -> Result<()> {
        let polygon = Polygon::new(
            LineString::from(vec![
                (0.0, 2.0),
                (1.4, 1.4),
                (2.0, 0.0),
                (1.4, -1.4),
                (0.0, -2.0),
                (-1.4, -1.4),
                (-2.0, 0.0),
                (-1.4, 1.4),
                (0.0, 2.0),
            ]),
            vec![LineString::from(vec![
                (0.0, 1.0),
                (0.7, 0.7),
                (1.0, 0.0),
                (0.7, -0.7),
                (0.0, -1.0),
                (-0.7, -0.7),
                (-1.0, 0.0),
                (-0.7, 0.7),
                (0.0, 1.0),
            ])],
        );
        let polygon = BezierPolygon::fit_polygon(polygon, NonNegativeF64::clamped_from(0.2))?;
        let area = AreaObject::new(None, polygon);

        assert_eq!(area.geometry.interiors().len(), 1);
        for ring in std::iter::once(area.geometry.exterior()).chain(area.geometry.interiors()) {
            assert!(ring.is_closed());
            assert_eq!(ring.num_vertices(), ring.num_segments() + 1);
            assert!(ring.vertex_marks().iter().all(|marks| !marks.is_marked()));
        }
        assert!(
            area.geometry
                .exterior()
                .geometry()
                .segments()
                .any(BezierSegment::is_bezier_curve)
        );
        Ok(())
    }
}
