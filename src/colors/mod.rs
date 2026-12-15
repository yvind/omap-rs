mod color;
mod color_ref;
mod color_set;
mod ids;

use std::str::FromStr;

pub use color::{Color, ColorComponent, MixedColor, SpotColor, SymbolColor};
pub use color_ref::ColorRef;
pub use color_set::ColorSet;
pub(crate) use ids::ColorKey;
pub use ids::{ColorId, ColorKind, MixedColorId, SpotColorId};
use quick_xml::{
    Writer,
    events::{BytesStart, Event},
};

use crate::utils::UnitF64;
use crate::{Error, Result};

/// A CMYK color value with each component in the range `[0, 1]`.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Cmyk {
    /// Cyan component.
    pub c: UnitF64,
    /// Magenta component.
    pub m: UnitF64,
    /// Yellow component.
    pub y: UnitF64,
    /// Key (black) component.
    pub k: UnitF64,
}

impl Cmyk {
    /// Create a new Cmyk value. Range of 0..=1
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotInUnitInterval`] if any component is outside
    /// `[0, 1]`.
    pub fn new(c: f64, m: f64, y: f64, k: f64) -> Result<Self> {
        Ok(Self {
            c: c.try_into()?,
            m: m.try_into()?,
            y: y.try_into()?,
            k: k.try_into()?,
        })
    }

    /// Get the CMYK values rounded to the nearest `decimals` decimals
    pub fn as_rounded_fractions(self, decimals: i32) -> [f64; 4] {
        let factor = 10_f64.powi(decimals);
        let inv_factor = 1. / factor;
        [
            (self.c.get() * factor).round() * inv_factor,
            (self.m.get() * factor).round() * inv_factor,
            (self.y.get() * factor).round() * inv_factor,
            (self.k.get() * factor).round() * inv_factor,
        ]
    }
}

impl From<Rgb> for Cmyk {
    fn from(value: Rgb) -> Self {
        let r = value.r.get();
        let g = value.g.get();
        let b = value.b.get();

        let k = 1.0 - r.max(g).max(b);
        if (1.0 - k) < 0.001 {
            return Self {
                c: UnitF64::zero(),
                m: UnitF64::zero(),
                y: UnitF64::zero(),
                k: UnitF64::one(),
            };
        }

        let c = (1.0 - r - k) / (1.0 - k);
        let m = (1.0 - g - k) / (1.0 - k);
        let y = (1.0 - b - k) / (1.0 - k);

        Self {
            c: UnitF64::clamped_from(c),
            m: UnitF64::clamped_from(m),
            y: UnitF64::clamped_from(y),
            k: UnitF64::clamped_from(k),
        }
    }
}

/// An RGB color value with each component in the range `[0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Rgb {
    /// Red component.
    pub r: UnitF64,
    /// Green component.
    pub g: UnitF64,
    /// Blue component.
    pub b: UnitF64,
}

impl FromStr for Rgb {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_hexstring(s)
    }
}

impl std::fmt::Display for Rgb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fn to_hex(value: UnitF64, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            let value = (value.get() * 255.).round() as u32;
            write!(f, "{value:02x}")
        }
        write!(f, "#")?;
        to_hex(self.r, f)?;
        to_hex(self.g, f)?;
        to_hex(self.b, f)
    }
}

impl From<Argb> for Rgb {
    fn from(value: Argb) -> Self {
        Self {
            r: value.r,
            g: value.g,
            b: value.b,
        }
    }
}

impl Rgb {
    fn from_hexstring(s: &str) -> Result<Self> {
        let (_, s) = s.split_once('#').ok_or(Error::ColorError)?;
        if s.len() != 6 {
            return Err(Error::ColorError);
        }
        let mut pieces = s.as_bytes().chunks(2).map(|b| str::from_utf8(b));
        let r = u8::from_str_radix(pieces.next().ok_or(Error::ColorError)??, 16)?;
        let g = u8::from_str_radix(pieces.next().ok_or(Error::ColorError)??, 16)?;
        let b = u8::from_str_radix(pieces.next().ok_or(Error::ColorError)??, 16)?;

        Ok(Self {
            r: UnitF64::clamped_from(r as f64 / 255.),
            g: UnitF64::clamped_from(g as f64 / 255.),
            b: UnitF64::clamped_from(b as f64 / 255.),
        })
    }
}

impl From<Cmyk> for Rgb {
    fn from(value: Cmyk) -> Self {
        let r = (1.0 - value.c.get()) * (1.0 - value.k.get());
        let g = (1.0 - value.m.get()) * (1.0 - value.k.get());
        let b = (1.0 - value.y.get()) * (1.0 - value.k.get());

        Self {
            r: UnitF64::clamped_from(r),
            g: UnitF64::clamped_from(g),
            b: UnitF64::clamped_from(b),
        }
    }
}

impl Default for Rgb {
    fn default() -> Self {
        Self {
            r: UnitF64::one(),
            g: UnitF64::one(),
            b: UnitF64::one(),
        }
    }
}

/// A color's CMYK and RGB values. Either both are given, or one is converted
/// from the other. CMYK is used for print and RGB on screen, so given values
/// can differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ColorValues<C, R> {
    /// Both values are given.
    Both {
        /// The CMYK value, used for print.
        cmyk: C,
        /// The RGB value, used on screen.
        rgb: R,
    },
    /// The RGB value is converted from the CMYK value.
    RgbFromCmyk {
        /// The CMYK value, used for print and converted for screen.
        cmyk: C,
    },
    /// The CMYK value is converted from the RGB value.
    CmykFromRgb {
        /// The RGB value, used on screen and converted for print.
        rgb: R,
    },
}

/// The CMYK and RGB values of a [`SpotColor`].
pub type SpotColorValues = ColorValues<Cmyk, Rgb>;

/// The CMYK and RGB values of a [`MixedColor`]. Each may also be computed
/// from its components.
pub type MixedColorValues = ColorValues<Source<Cmyk>, Source<Rgb>>;

impl<C, R> ColorValues<C, R> {
    /// The two values as the file stores them. `None` when converted from the
    /// other.
    fn sides(self) -> (Option<C>, Option<R>) {
        match self {
            Self::Both { cmyk, rgb } => (Some(cmyk), Some(rgb)),
            Self::RgbFromCmyk { cmyk } => (Some(cmyk), None),
            Self::CmykFromRgb { rgb } => (None, Some(rgb)),
        }
    }

    /// The inverse of [`Self::sides`]. If both are converted from each other,
    /// `fallback` is used as the CMYK value.
    fn from_sides(cmyk: Option<C>, rgb: Option<R>, fallback: C) -> Self {
        match (cmyk, rgb) {
            (Some(cmyk), Some(rgb)) => Self::Both { cmyk, rgb },
            (Some(cmyk), None) => Self::RgbFromCmyk { cmyk },
            (None, Some(rgb)) => Self::CmykFromRgb { rgb },
            (None, None) => Self::RgbFromCmyk { cmyk: fallback },
        }
    }
}

impl SpotColorValues {
    /// The CMYK value, converted from RGB if it is not given.
    pub fn cmyk(self) -> Cmyk {
        match self {
            Self::Both { cmyk, .. } | Self::RgbFromCmyk { cmyk } => cmyk,
            Self::CmykFromRgb { rgb } => rgb.into(),
        }
    }

    /// The RGB value, converted from CMYK if it is not given.
    pub fn rgb(self) -> Rgb {
        match self {
            Self::Both { rgb, .. } | Self::CmykFromRgb { rgb } => rgb,
            Self::RgbFromCmyk { cmyk } => cmyk.into(),
        }
    }
}

/// Where a [`MixedColor`] value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Source<T> {
    /// Computed from the components.
    SpotColors,
    /// Given.
    Given(T),
}

/// Writes the `<cmyk>` and `<rgb>` elements, which say where each value comes
/// from. A value is `None` when converted from the other.
fn write_sides<W: std::io::Write>(
    writer: &mut Writer<W>,
    cmyk: Option<Source<Cmyk>>,
    rgb: Option<Source<Rgb>>,
) -> Result<()> {
    // A given CMYK value is written on the `<color>` element instead.
    let cmyk_method = match cmyk {
        None => "rgb",
        Some(Source::SpotColors) => "spotcolor",
        Some(Source::Given(_)) => "custom",
    };
    writer.write_event(Event::Empty(
        BytesStart::new("cmyk").with_attributes([("method", cmyk_method)]),
    ))?;

    let element = BytesStart::new("rgb");
    let element = match rgb {
        None => element.with_attributes([("method", "cmyk")]),
        Some(Source::SpotColors) => element.with_attributes([("method", "spotcolor")]),
        Some(Source::Given(rgb)) => element.with_attributes([
            ("method", "custom"),
            ("r", format!("{:.3}", rgb.r.get()).as_str()),
            ("g", format!("{:.3}", rgb.g.get()).as_str()),
            ("b", format!("{:.3}", rgb.b.get()).as_str()),
        ]),
    };
    writer.write_event(Event::Empty(element))?;
    Ok(())
}

/// An RGB color value with each component in the range `[0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Argb {
    /// Alpha component
    pub a: UnitF64,
    /// Red component.
    pub r: UnitF64,
    /// Green component.
    pub g: UnitF64,
    /// Blue component.
    pub b: UnitF64,
}

impl FromStr for Argb {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (_, split) = s.split_once('#').ok_or(Error::ColorError)?;
        if split.len() < 8 {
            Ok(Rgb::from_hexstring(s)?.into())
        } else {
            Self::from_hexstring(s)
        }
    }
}

impl std::fmt::Display for Argb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fn to_hex(value: UnitF64, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            let value = (value.get() * 255.).round() as u32;
            write!(f, "{value:02x}")
        }

        write!(f, "#")?;
        to_hex(self.a, f)?;
        to_hex(self.r, f)?;
        to_hex(self.g, f)?;
        to_hex(self.b, f)
    }
}

impl From<Rgb> for Argb {
    fn from(value: Rgb) -> Self {
        Self {
            a: UnitF64::one(),
            r: value.r,
            g: value.g,
            b: value.b,
        }
    }
}

impl Default for Argb {
    fn default() -> Self {
        Self {
            a: UnitF64::one(),
            r: UnitF64::zero(),
            g: UnitF64::zero(),
            b: UnitF64::zero(),
        }
    }
}

impl Argb {
    fn from_hexstring(s: &str) -> Result<Self> {
        let (_, s) = s.split_once('#').ok_or(Error::ColorError)?;
        if s.len() != 8 {
            return Err(Error::ColorError);
        }
        let mut pieces = s.as_bytes().chunks(2).map(|b| str::from_utf8(b));
        let a = u8::from_str_radix(pieces.next().ok_or(Error::ColorError)??, 16)?;
        let r = u8::from_str_radix(pieces.next().ok_or(Error::ColorError)??, 16)?;
        let g = u8::from_str_radix(pieces.next().ok_or(Error::ColorError)??, 16)?;
        let b = u8::from_str_radix(pieces.next().ok_or(Error::ColorError)??, 16)?;

        Ok(Self {
            a: UnitF64::clamped_from(a as f64 / 255.),
            r: UnitF64::clamped_from(r as f64 / 255.),
            g: UnitF64::clamped_from(g as f64 / 255.),
            b: UnitF64::clamped_from(b as f64 / 255.),
        })
    }
}
