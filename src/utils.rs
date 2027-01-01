use std::{f64::consts::PI, str::FromStr};

use geo_types::Coord;

use crate::{Error, Result};

/// Whether serde leaves out a field with this value.
///
/// A field that can be left out has the default of its type, not that of the struct it
/// is in, when it is read. So saved maps change if the default of a type does.
#[cfg(feature = "serde")]
pub(crate) fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A symbol code of the form `A.B.C`, where `C` and `B` can be left out.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Code {
    /// Major version / code component.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub major: u16,
    /// Minor version / code component.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub minor: u16,
    /// Patch version / code component.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub patch: u16,
}

impl Code {
    /// Construct a new Code. Trailing zeros are left out when it is displayed.
    pub const fn new(major: u16, minor: u16, patch: u16) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

impl FromStr for Code {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        let mut numbers = [0; 3];
        for (index, part) in value.split('.').enumerate() {
            *numbers.get_mut(index).ok_or(Error::BadCode)? = part.parse()?;
        }
        let [major, minor, patch] = numbers;
        Ok(Self::new(major, minor, patch))
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.minor, self.patch) {
            (0, 0) => write!(f, "{}", self.major),
            (minor, 0) => write!(f, "{}.{minor}", self.major),
            (minor, patch) => write!(f, "{}.{minor}.{patch}", self.major),
        }
    }
}

/// A f64, but only allowed to be in the unit interval 0.0..=1.0
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "f64"))]
pub struct UnitF64(f64);

impl UnitF64 {
    /// Get the inner `f64` value.
    pub fn get(self) -> f64 {
        self.0
    }

    /// Get `UnitF64` from a f64, clamp values outside of the unit interval and map NaN to 0.
    pub fn clamped_from(value: f64) -> Self {
        if value.is_nan() {
            Self(0.)
        } else {
            Self(value.clamp(0., 1.))
        }
    }

    /// Get the unit value
    pub fn one() -> Self {
        Self(1.)
    }

    /// Get the zero value
    pub fn zero() -> Self {
        Self(0.)
    }
}

/// Tries to create a `UnitF64` from a f64, but succeeds only for values in the unit interval
impl TryFrom<f64> for UnitF64 {
    type Error = Error;

    fn try_from(v: f64) -> Result<Self, Self::Error> {
        if v.is_finite() && (0.0..=1.0).contains(&v) {
            Ok(Self(v))
        } else {
            Err(Error::NotInUnitInterval)
        }
    }
}

/// A f64, but not allowed to be 0 or less
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "f64"))]
pub struct PositiveF64(f64);

impl Default for PositiveF64 {
    fn default() -> Self {
        Self::one()
    }
}

impl PositiveF64 {
    /// Get the inner `f64` value.
    pub fn get(self) -> f64 {
        self.0
    }

    /// Get the unit value
    pub fn one() -> Self {
        Self(1.)
    }
}

/// Tries to create a [`PositiveF64`] from a f64, but succeeds only for strictly positive values
impl TryFrom<f64> for PositiveF64 {
    type Error = Error;

    fn try_from(v: f64) -> Result<Self> {
        if v.is_finite() && v > 0. {
            Ok(Self(v))
        } else {
            Err(Error::NotPositiveF64)
        }
    }
}

/// A f64, but not allowed to be negative
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "f64"))]
pub struct NonNegativeF64(f64);

impl NonNegativeF64 {
    /// Get the inner f64
    pub fn get(self) -> f64 {
        self.0
    }

    /// Get `NonNegativeF64` from a f64, clamp negative values to 0. and non-finite values to 0..
    pub fn clamped_from(value: f64) -> Self {
        if !value.is_finite() {
            Self(0.)
        } else {
            Self(value.max(0.))
        }
    }

    /// Get the unit value
    pub fn one() -> Self {
        Self(1.)
    }

    /// Get the zero value
    pub fn zero() -> Self {
        Self(0.)
    }
}

/// Tries to create a `NonNegativeF64` from a f64, but succeeds only for non-negative values
impl TryFrom<f64> for NonNegativeF64 {
    type Error = Error;

    fn try_from(v: f64) -> Result<Self> {
        if v.is_finite() && v >= 0. {
            Ok(Self(v))
        } else {
            Err(Error::NotNonNegativeF64)
        }
    }
}

/// A transformed position, and what the transform does around it.
pub(crate) struct LocalTransform {
    pub(crate) position: Coord,
    /// What a step along the x-axis becomes.
    pub(crate) x_axis: Coord,
    /// What a step along the y-axis becomes.
    pub(crate) y_axis: Coord,
}

impl LocalTransform {
    pub(crate) fn is_mirrored(&self) -> bool {
        self.x_axis.x * self.y_axis.y < self.x_axis.y * self.y_axis.x
    }

    /// The rotation of something that cannot be mirrored, such as a point
    /// symbol, from its rotation before. If mirrored, the direction it faces
    /// is mirrored.
    pub(crate) fn rotate(&self, rotation: f64) -> f64 {
        let (x, y) = (self.x_axis, self.y_axis);
        if self.is_mirrored() {
            (x.y + y.x).atan2(x.x - y.y) - PI - rotation
        } else {
            (x.y - y.x).atan2(x.x + y.y) + rotation
        }
    }

    /// Transform `position` and estimate the transform around it.
    pub(crate) fn try_at<E, F>(position: Coord, transform: F) -> Result<Self, E>
    where
        F: Fn(Coord) -> Result<Coord, E>,
    {
        let delta = |half: Coord| -> Result<Coord, E> {
            Ok(transform(position + half)? - transform(position - half)?)
        };
        let x_axis = delta(Coord { x: 0.5, y: 0. })?;
        let y_axis = delta(Coord { x: 0., y: 0.5 })?;
        Ok(Self {
            position: transform(position)?,
            x_axis,
            y_axis,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Code;

    #[test]
    fn a_code_is_parsed_and_displayed_without_trailing_zeros() {
        for (text, displayed) in [
            ("101", "101"),
            ("101.0", "101"),
            ("101.2", "101.2"),
            ("101.0.3", "101.0.3"),
        ] {
            let code: Code = text.parse().expect("is a code");
            assert_eq!(code.to_string(), displayed);
        }
        assert!("1.2.3.4".parse::<Code>().is_err());
        assert!("101.".parse::<Code>().is_err());
    }
}
