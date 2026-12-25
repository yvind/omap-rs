//! The file's numbers: coordinates and lengths in micrometres of paper, and
//! decimals.

use geo_types::Coord;

use crate::NonNegativeF64;
use crate::xml::{Error, Result};

/// The largest coordinate, in millimetres, the file's integer micrometres hold.
const FILE_COORD_MAX: f64 = ((i32::MAX / 1000) - 1) as f64;

/// `value` rounded to `places` decimals, for one computed from what a file says:
/// this hides that floats are not exact.
pub(in crate::xml) fn rounded(value: f64, places: i32) -> f64 {
    let factor = 10_f64.powi(places);
    (value * factor).round() / factor
}

pub(in crate::xml) fn to_file_coords(map_coord: Coord) -> Result<Coord<i32>> {
    Ok(Coord {
        x: to_file_value(map_coord.x)?,
        y: -to_file_value(map_coord.y)?,
    })
}

pub(in crate::xml) fn to_file_value(value: f64) -> Result<i32> {
    if !value.is_finite() || value.abs() > FILE_COORD_MAX {
        return Err(Error::MapCoordOutOfBounds);
    }
    Ok((value * 1000.).round() as i32)
}

pub(in crate::xml) fn from_file_value(value: i32) -> f64 {
    value as f64 / 1000.
}

pub(in crate::xml) fn from_file_coords(file_coord: Coord<i32>) -> Coord {
    Coord {
        x: from_file_value(file_coord.x),
        y: -from_file_value(file_coord.y),
    }
}

impl NonNegativeF64 {
    /// The files uses 1/1000 mm as the unit
    pub(in crate::xml) fn to_file_value(self) -> Result<u32> {
        Ok(to_file_value(self.get())?.unsigned_abs())
    }

    /// Create from file value (1/1000 mm integer) to mm
    pub(in crate::xml) fn from_file_value(value: u32) -> Self {
        Self::clamped_from(from_file_value(value as i32))
    }
}
