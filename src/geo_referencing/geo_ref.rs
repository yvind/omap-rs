use std::num::NonZeroU32;

use geo_types::Coord;
#[cfg(feature = "geo_ref")]
use proj_core::{CrsDef, LinearUnit, ProjectedCrsDef, ProjectionMethod, Transform};

use super::CrsType;
#[cfg(feature = "geo_ref")]
use crate::{Error, Result};
use crate::{PositiveF64, geo_referencing::MapTransform};

/// Source of the magnetic declination at a map's reference point.
///
/// Only the resulting paper orientation is recorded in an OMAP file.
#[cfg(feature = "geo_ref")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Declination {
    /// Use the World Magnetic Model for today's local date.
    Today,
    /// Use the model for this date. The bundled models cover 2020 through 2029.
    On(chrono::NaiveDate),
    /// Use a known declination in degrees east of true north, bypassing the model.
    Degrees(f64),
}

/// How the map is placed in the world. Projected units are assumed to be
/// metres.
///
/// Changing a field does not move objects. Use [`crate::Omap::reproject`] to
/// keep them in place on the ground.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GeoRef {
    /// The scale denominator.
    pub scale_denominator: NonZeroU32,
    /// The grid scale factor.
    pub grid_scale_factor: PositiveF64,
    /// Additional scale correction for elevation or a measured paper scale.
    pub auxiliary_scale_factor: PositiveF64,
    /// Clockwise angle in degrees from geographic north to the top of the paper.
    ///
    /// This equals magnetic declination on a magnetic-north-up map.
    pub declination_deg: f64,
    /// The angle from grid north to geographic north at the reference point.
    pub convergence_deg: f64,
    /// The CRS. Changing it may make the other fields wrong.
    pub crs_type: CrsType,
    /// The reference point on the map, in mm.
    pub map_ref_point: Coord,
    /// The reference point in projected units (metres).
    pub projected_ref_point: Coord,
    /// The reference point in WGS84 degrees. Ignored for a local CRS.
    pub geographic_ref_point_deg: Coord,
}

impl GeoRef {
    /// The transform is used to go from map coordinates to projected coordinates or back
    #[cfg_attr(
        feature = "geo_ref",
        doc = "",
        doc = "The returned transform compiles its WGS84 operation once and reuses it,",
        doc = "so keep it around instead of asking for a new one per object."
    )]
    pub fn create_transform(&self) -> MapTransform {
        MapTransform::from_geo_ref(self)
    }

    /// Like [`Self::create_transform`], but fails up front if the CRS cannot be
    /// related to WGS84 instead of deferring that error to every call to a WGS84 conversion.
    ///
    /// # Errors
    ///
    /// Returns an error of a transform between the map and WGS84 cannot be made
    #[cfg(feature = "geo_ref")]
    pub fn try_get_transform(&self) -> Result<MapTransform> {
        MapTransform::try_from_geo_ref(self)
    }

    /// Create a new local georeferencing with the given map scale.
    pub fn new(scale: NonZeroU32) -> Self {
        Self {
            scale_denominator: scale,
            grid_scale_factor: PositiveF64::default(),
            auxiliary_scale_factor: PositiveF64::default(),
            declination_deg: 0.,
            convergence_deg: 0.,
            crs_type: CrsType::Local,
            map_ref_point: Coord::zero(),
            projected_ref_point: Coord::zero(),
            geographic_ref_point_deg: Coord::zero(),
        }
    }

    /// Clockwise angle from projected grid north to the top of the paper.
    /// grivation = declination - convergence
    pub fn grivation_deg(&self) -> f64 {
        self.declination_deg - self.convergence_deg
    }

    /// Get the combined grid and auxiliary scale factor.
    pub fn combined_scale_factor(&self) -> f64 {
        self.auxiliary_scale_factor.get() * self.grid_scale_factor.get()
    }

    /// Get the ground distance, in the projection's units, spanned by one millimetre of map
    pub fn map_to_ground_scale(&self) -> f64 {
        self.combined_scale_factor() * self.scale_denominator.get() as f64 / 1000.
    }

    /// Get the PROJ.4 projection string for this CRS, if available.
    pub fn proj_string(&self) -> Option<String> {
        self.crs_type.proj_string()
    }

    /// Get the EPSG code for this CRS, if available.
    pub fn epsg_code(&self) -> Option<u16> {
        self.crs_type.epsg_code()
    }
}

#[cfg(feature = "geo_ref")]
impl GeoRef {
    /// Initialise full georeferencing from a projected reference point, CRS, elevation and scale.
    ///
    /// Computes declination, convergence and scale factors automatically.
    /// Requires the `geo_ref` feature.
    ///
    /// # Errors
    ///
    /// Returns an error if the CRS cannot be parsed or transformed, the
    /// reference point is invalid, or magnetic-model data cannot be computed.
    pub fn initialize(
        projected_ref_point: Coord,
        crs: CrsType,
        meters_above_sea: f64,
        scale: NonZeroU32,
    ) -> Result<Self> {
        if matches!(crs, CrsType::Local) {
            return Self::projected_reference(projected_ref_point, crs, scale);
        }
        Self::initialize_with_north(
            projected_ref_point,
            crs,
            meters_above_sea,
            scale,
            Declination::Today,
            0.,
        )
    }

    /// Georeference an existing sheet using its magnetic north direction.
    ///
    /// Supply the projected position of the paper origin in metres. Measure
    /// `magnetic_north_on_paper_deg` clockwise from paper up to the north arrow.
    /// A sheet with magnetic north up has an angle of zero. With a declination of
    /// 5° east and an arrow pointing 25° right, paper up points 20° west of true
    /// north. The resulting [`Self::declination_deg`] is therefore −20°.
    /// Grid convergence is computed independently from the CRS.
    ///
    /// ```
    /// # fn main() -> omap::Result<()> {
    /// use omap::{Omap, geo_referencing::{CrsType, Declination, GeoRef, NaiveDate}, geo_types::Coord};
    /// let mut map = Omap::default_15_000()?;
    /// let date = NaiveDate::from_ymd_opt(2020, 6, 1).expect("valid date");
    /// map.geo_referencing = GeoRef::initialize_with_north(
    ///     Coord { x: 638_845., y: 6_854_032. },
    ///     CrsType::Epsg(25832), 600., map.geo_referencing.scale_denominator,
    ///     Declination::On(date), 22.,
    /// )?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error for a local CRS, invalid projection or reference point,
    /// non-finite inputs, a manual declination outside ±180°, or an unsupported
    /// model date or elevation. Use [`Declination::Degrees`] for older maps.
    pub fn initialize_with_north(
        projected_ref_point: Coord,
        crs: CrsType,
        meters_above_sea: f64,
        scale: NonZeroU32,
        declination: Declination,
        magnetic_north_on_paper_deg: f64,
    ) -> Result<Self> {
        if matches!(crs, CrsType::Local) {
            return Err(Error::LocalCrsHasNoDefinition);
        }
        if !projected_ref_point.x.is_finite()
            || !projected_ref_point.y.is_finite()
            || !meters_above_sea.is_finite()
            || !magnetic_north_on_paper_deg.is_finite()
        {
            return Err(Error::InvalidGeoreferencing);
        }
        let mut geo = Self::projected_reference(projected_ref_point, crs, scale)?;
        let location = geo.geographic_ref_point_deg;
        let degrees = match declination {
            Declination::Degrees(value) => value,
            Declination::On(date) => Self::get_declination(location, meters_above_sea, date)?,
            Declination::Today => Self::get_declination(
                location,
                meters_above_sea,
                chrono::Local::now().date_naive(),
            )?,
        };
        if !(-180.0..=180.0).contains(&degrees) {
            return Err(Error::InvalidGeoreferencing);
        }
        let angle = degrees - magnetic_north_on_paper_deg % 360.;
        geo.declination_deg = if angle > 180. {
            angle - 360.
        } else if angle < -180. {
            angle + 360.
        } else {
            angle
        };
        geo.auxiliary_scale_factor =
            Self::get_elevation_scale_factor(location, meters_above_sea).try_into()?;
        Ok(geo)
    }

    // Set up a grid-aligned map without consulting the clock or magnetic model.
    // Callers may supply an orientation and scale from independent observations.
    pub(super) fn projected_reference(
        projected_ref_point: Coord,
        crs: CrsType,
        scale: NonZeroU32,
    ) -> Result<Self> {
        let mut geo = Self::new(scale);
        geo.projected_ref_point = projected_ref_point;
        if matches!(crs, CrsType::Local) {
            return Ok(geo);
        }

        let local_crs = crs.to_crs_def()?;
        let geographic_crs = proj_wkt::parse_crs("EPSG:4326")?;
        let transform = Transform::from_horizontal_components(&local_crs, &geographic_crs)?;
        geo.geographic_ref_point_deg = transform.convert(projected_ref_point)?;
        (geo.convergence_deg, geo.grid_scale_factor) =
            Self::get_convergence_and_grid_scale_factor(&local_crs, geo.geographic_ref_point_deg)?;
        geo.declination_deg = geo.convergence_deg;
        geo.crs_type = crs;
        Ok(geo)
    }

    #[cfg(feature = "geo_ref")]
    fn get_convergence_and_grid_scale_factor(
        local_proj: &CrsDef,
        geo_ref_point_deg: Coord,
    ) -> Result<(f64, PositiveF64)> {
        let baseline_proj = CrsDef::Projected(ProjectedCrsDef::new_with_base_geographic_crs(
            0,
            4326,
            proj_core::datum::WGS84,
            ProjectionMethod::ObliqueStereographic {
                lon0: geo_ref_point_deg.x,
                lat0: geo_ref_point_deg.y,
                k0: 1.0,
                false_easting: 0.0,
                false_northing: 0.0,
            },
            LinearUnit::metre(),
            "WGS 84 convergence baseline",
        ));

        // The projected CRS is anonymous, but its registered WGS84 base CRS
        // lets proj-core select an operation directly to the local CRS.
        let transform = Transform::from_horizontal_components(&baseline_proj, local_proj)?;

        const D: f64 = 1000.0;
        let meridian =
            geo_types::Line::new(Coord { x: 0., y: -D / 2. }, Coord { x: 0., y: D / 2. });
        let parallel =
            geo_types::Line::new(Coord { x: -D / 2., y: 0. }, Coord { x: D / 2., y: 0. });

        // Project the stereographic baselines to the local grid
        let projected_meridian = transform.convert_geometry(meridian)?;
        let projected_parallel = transform.convert_geometry(parallel)?;

        // Points on the same meridian
        let meridian_delta = projected_meridian.delta() / D;
        let parallel_delta = projected_parallel.delta() / D;

        let determinant = parallel_delta.x * meridian_delta.y - parallel_delta.y * meridian_delta.x;
        if determinant < 0.00001 {
            Err(Error::ProjScaleToleranceError)?;
        }

        let convergence =
            (parallel_delta.y - meridian_delta.x).atan2(parallel_delta.x + meridian_delta.y);

        let grid_scale_factor = determinant.sqrt();

        Ok((convergence.to_degrees(), grid_scale_factor.try_into()?))
    }

    #[cfg(feature = "geo_ref")]
    fn get_elevation_scale_factor(geo_ref_point_deg: Coord, meters_above_sea_level: f64) -> f64 {
        // this is (ellipsoid_radius / (ellipsoid_radius + m_above_ellipsoid))
        //
        // ellipsoid_radius = R_equator * (1 - f * sin^2(lat))
        // f = 1 / 298.257223563
        // R_equator = 6378137.0m
        const F: f64 = 1. / 298.257223563;
        const R_EQUATOR: f64 = 6378137.;

        let ellipsoid_radius =
            R_EQUATOR * (1. - F * geo_ref_point_deg.y.to_radians().sin().powi(2));

        ellipsoid_radius / (ellipsoid_radius + meters_above_sea_level)
    }

    #[cfg(feature = "geo_ref")]
    fn get_declination(
        geo_ref_point_deg: Coord,
        meters_above_sea_level: f64,
        date: chrono::NaiveDate,
    ) -> Result<f64> {
        use chrono::Datelike as _;
        use world_magnetic_model::{
            GeomagneticField,
            time::Date,
            uom::si::{
                angle::{Angle, degree},
                length::{Length, meter},
            },
        };

        let model_date = Date::from_ordinal_date(date.year(), date.ordinal() as u16)
            .map_err(|_invalid_date| world_magnetic_model::Error::DateOutsideOfValidityRange)?;

        let field = GeomagneticField::new(
            Length::new::<meter>(meters_above_sea_level as f32),
            Angle::new::<degree>(geo_ref_point_deg.y as f32),
            Angle::new::<degree>(geo_ref_point_deg.x as f32),
            model_date,
        )?;
        let dec = field.declination().get::<degree>();

        Ok(dec as f64)
    }
}
