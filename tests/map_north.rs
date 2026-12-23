#![cfg(feature = "geo_ref")]

use std::num::NonZeroU32;

use omap::{
    Error, Omap, Result,
    geo_referencing::{CrsType, Declination, GeoRef, NaiveDate},
    geo_types::Coord,
};

const CENTER: Coord = Coord {
    x: 642_452.,
    y: 6_850_525.,
};
const SCALE: NonZeroU32 = NonZeroU32::new(15_000).unwrap();

fn reference(source: Declination, tilt: f64) -> Result<GeoRef> {
    GeoRef::initialize_with_north(CENTER, CrsType::Epsg(25832), 600., SCALE, source, tilt)
}

#[test]
fn manual_declination_and_tilt_place_the_north_arrow() -> Result<()> {
    for tilt in [25.0, -8.0, 0.0] {
        let geo = reference(Declination::Degrees(5.), tilt)?;
        assert_eq!(geo.declination_deg, 5. - tilt);
        assert!((geo.convergence_deg - 2.378).abs() < 0.001);
        let (x, y) = tilt.to_radians().sin_cos();
        let delta = geo.create_transform().to_projected(Coord { x, y }) - CENTER;
        let bearing = delta.x.atan2(delta.y).to_degrees();
        assert!((bearing - (5. - geo.convergence_deg)).abs() < 1e-7);
    }
    Ok(())
}

#[test]
fn explicit_dates_are_reproducible_and_use_the_requested_model() -> Result<()> {
    let on = |year| Declination::On(NaiveDate::from_ymd_opt(year, 6, 1).expect("valid date"));
    let old = reference(on(2020), 0.)?;
    let new = reference(on(2025), 0.)?;
    assert_eq!(old, reference(on(2020), 0.)?);
    assert!((new.declination_deg - old.declination_deg).abs() > 0.1);
    assert_eq!(new.grid_scale_factor, old.grid_scale_factor);
    assert_eq!(new.convergence_deg, old.convergence_deg);
    assert_eq!(
        old,
        reference(Declination::Degrees(old.declination_deg), 0.)?
    );
    for year in [2019, 2030] {
        assert!(matches!(reference(on(year), 0.), Err(Error::WmmError(_))));
    }
    Ok(())
}

#[test]
fn effective_north_survives_omap_round_trip() -> Result<()> {
    let mut map = Omap::new(SCALE);
    map.geo_referencing = reference(Declination::Degrees(-4.5), 22.)?;
    let mut bytes = Vec::new();
    map.to_writer(&mut bytes)?;
    let back = Omap::from_bytes(bytes)?.geo_referencing;
    assert_eq!(back.declination_deg, -26.5);
    assert!((back.grivation_deg() - map.geo_referencing.grivation_deg()).abs() < 1e-10);
    Ok(())
}

#[test]
fn invalid_angles_are_rejected_and_local_initialization_stays_available() -> Result<()> {
    for angle in [f64::NAN, f64::INFINITY, -181.] {
        assert!(matches!(
            reference(Declination::Degrees(angle), 0.),
            Err(Error::InvalidGeoreferencing)
        ));
    }
    assert!(matches!(
        reference(Declination::Degrees(0.), f64::NAN),
        Err(Error::InvalidGeoreferencing)
    ));
    assert_eq!(
        reference(Declination::Degrees(5.), 352.)?.declination_deg,
        13.
    );
    assert!(matches!(
        GeoRef::initialize_with_north(CENTER, CrsType::Local, 0., SCALE, Declination::Today, 0.,),
        Err(Error::LocalCrsHasNoDefinition)
    ));
    let local = GeoRef::initialize(CENTER, CrsType::Local, 0., SCALE)?;
    assert_eq!(local.projected_ref_point, CENTER);
    assert_eq!(local.grivation_deg(), 0.);
    Ok(())
}
