use geo_types::Coord;
use std::path::PathBuf;

use super::template_transform::TemplateTransformations;
use crate::{
    Result, Transformable,
    geo_referencing::GeoRef,
    templates::template_transform::{PassPoint, TemplateTransform},
};

/// A template attached to the map.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Template {
    /// What every kind of template has.
    pub common: TemplateCommon,
    /// What kind of file it is, and what only that kind has.
    pub kind: TemplateKind,
}

/// What is in the file of a [`Template`].
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TemplateKind {
    /// A raster image.
    Image {
        /// Coordinate reference system of the image, if georeferenced.
        crs_spec: Option<String>,
    },
    /// A map file.
    Map,
    /// A GPS track.
    Track(VectorGeoreferencing),
    /// Geospatial raster data, read with GDAL.
    Gdal {
        /// Coordinate reference system of the raster data, if georeferenced.
        crs_spec: Option<String>,
    },
    /// Geospatial vector data, read with OGR.
    Ogr(VectorGeoreferencing),
}

/// How a track or other vector data is georeferenced, if other than as the map.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct VectorGeoreferencing {
    /// Coordinate reference system of the data.
    pub crs_spec: Option<String>,
    /// Projected coordinate reference system used for the data.
    pub projected_crs_spec: Option<String>,
    /// A georeferencing of its own.
    pub explicit: Option<Box<GeoRef>>,
}

/// A georeferenced template is left where it is, as its placement is derived from
/// CRS metadata.
impl Transformable for Template {
    fn try_transform<E>(&mut self, transform: impl Fn(Coord) -> Result<Coord, E>) -> Result<(), E> {
        match &mut self.common.transformations {
            Some(transformations) if !self.common.is_georeferenced => {
                transformations.try_transform(transform)
            }
            _ => Ok(()),
        }
    }
}

/// The common properties shared by all template types.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TemplateCommon {
    /// Whether the template file was open (loaded) when the file was saved.
    pub is_open: bool,
    /// The filename without path, e.g. `"map.bmp"`.
    pub name: String,
    /// Absolute path to the template file.
    pub path: PathBuf,
    /// Path relative to the map file.
    pub relpath: PathBuf,
    /// Whether the template is in georeferenced mode.
    pub is_georeferenced: bool,
    /// Template group number (None = ungrouped).
    pub group: Option<u8>,
    /// Transformation data for non-georeferenced templates.
    pub transformations: Option<TemplateTransformations>,
}

impl TemplateCommon {
    /// Returns the active template transform, if present.
    pub fn active_transform(&self) -> Option<&TemplateTransform> {
        self.transformations.as_ref().map(|t| &t.active_transform)
    }

    /// Returns the other (inactive) template transform.
    pub fn other_transform(&self) -> Option<&TemplateTransform> {
        self.transformations.as_ref().map(|t| &t.other_transform)
    }

    /// Returns the pass-points, if any.
    pub fn passpoints(&self) -> &[PassPoint] {
        self.transformations.as_ref().map_or(&[], |t| &t.passpoints)
    }
}
