//! The standard maps bundled with the crate, stored in the XML format.

use std::num::NonZeroU32;

#[cfg(feature = "geo_ref")]
use geo_types::Coord;

use crate::Omap;
#[cfg(feature = "geo_ref")]
use crate::geo_referencing::{CrsType, GeoRef};

/// A standard map bundled with the crate: its colors and symbols at its scale,
/// with one empty part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Standard {
    /// ISOM 2017-2 at `1:15_000`.
    Isom15000,
    /// ISOM 2017-2 at `1:10_000`.
    Isom10000,
    /// `ISSprOM` 2019-2 at `1:4_000`.
    Issprom4000,
}

impl Standard {
    /// Every bundled standard.
    #[cfg(test)]
    const ALL: [Self; 3] = [Self::Isom15000, Self::Isom10000, Self::Issprom4000];

    /// The scale denominator the standard is drawn at.
    pub fn scale_denominator(self) -> NonZeroU32 {
        // Unwrapping a const is checked at compile time.
        const SCALE_15_000: NonZeroU32 = NonZeroU32::new(15_000).unwrap();
        const SCALE_10_000: NonZeroU32 = NonZeroU32::new(10_000).unwrap();
        const SCALE_4_000: NonZeroU32 = NonZeroU32::new(4_000).unwrap();
        match self {
            Self::Isom15000 => SCALE_15_000,
            Self::Isom10000 => SCALE_10_000,
            Self::Issprom4000 => SCALE_4_000,
        }
    }

    /// The bundled `.omap` file.
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Isom15000 => include_bytes!("../default_maps/isom_15000.omap"),
            Self::Isom10000 => include_bytes!("../default_maps/isom_10000.omap"),
            Self::Issprom4000 => include_bytes!("../default_maps/issprom_4000.omap"),
        }
    }
}

impl Omap {
    /// A map with the colors and symbols of `standard`, with local
    /// georeferencing.
    #[expect(
        clippy::expect_used,
        reason = "every bundled map is parsed by a test, so a failure is a crate bug"
    )]
    pub fn from_standard(standard: Standard) -> Self {
        super::read(standard.bytes())
            .expect("a bundled standard map parses")
            .map
    }

    /// A map with the colors and symbols of `standard`, georeferenced at
    /// `projected_ref_point` in `crs`, with magnetic north as on `date`. See
    /// [`GeoRef::initialize`].
    ///
    /// # Errors
    ///
    /// Returns an error if the georeferencing cannot be initialized, such as for
    /// a date before 2020 or after 2029.
    #[cfg(feature = "geo_ref")]
    pub fn from_standard_georeferenced(
        standard: Standard,
        projected_ref_point: Coord,
        crs: CrsType,
        meters_above_sea: f64,
        date: chrono::NaiveDate,
    ) -> crate::Result<Self> {
        let geo_referencing = GeoRef::initialize(
            projected_ref_point,
            crs,
            meters_above_sea,
            standard.scale_denominator(),
            date,
        )?;
        Ok(Self {
            geo_referencing,
            ..Self::from_standard(standard)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Standard;

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    /// [`Omap::from_standard`] is infallible because this holds.
    #[test]
    fn every_standard_parses_at_its_scale() -> TestResult {
        for standard in Standard::ALL {
            let map = super::super::read(standard.bytes())?.map;
            assert_eq!(
                map.geo_referencing.scale_denominator,
                standard.scale_denominator(),
                "{standard:?} is drawn at its scale"
            );
            map.validate()
                .unwrap_or_else(|error| panic!("{standard:?} dangles: {error}"));
        }
        Ok(())
    }
}
