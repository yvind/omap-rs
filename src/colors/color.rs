use super::{
    Cmyk, ColorId, ColorKind, ColorSet, MixedColorValues, Rgb, Source, SpotColorId, SpotColorValues,
};
use crate::NonNegativeF64;
use crate::utils::UnitF64;

/// How a color is put on those below it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BlendMode {
    /// It covers them, as far as it is opaque.
    #[default]
    Normal,
    /// It is multiplied with them, so they show through and get darker, as when
    /// one ink is printed on another.
    Multiply,
}

/// A named spot color with its own CMYK/RGB representation and screen parameters.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpotColor {
    /// The name.
    pub name: String,
    /// Whether this color knocks out colors below it.
    pub knockout: bool,
    /// How much this color covers those below it.
    pub opacity: UnitF64,
    /// How this color is put on those below it.
    pub blend_mode: BlendMode,
    /// The CMYK and RGB values.
    pub values: SpotColorValues,
    /// The ink name used in printing.
    pub spotcolor_name: String,
    /// Screen ruling frequency (lines per inch).
    pub screen_frequency: NonNegativeF64,
    /// Screen ruling angle in degrees.
    pub screen_angle_deg: f64,
}

impl SpotColor {
    /// A spot color with RGB converted from `cmyk`, and no screen settings.
    pub fn new(name: impl Into<String>, spotcolor_name: impl Into<String>, cmyk: Cmyk) -> Self {
        Self {
            name: name.into(),
            knockout: false,
            opacity: UnitF64::one(),
            blend_mode: BlendMode::Normal,
            values: SpotColorValues::RgbFromCmyk { cmyk },
            spotcolor_name: spotcolor_name.into(),
            screen_frequency: NonNegativeF64::default(),
            screen_angle_deg: 0.0,
        }
    }

    /// The CMYK value.
    pub fn cmyk(&self) -> Cmyk {
        self.values.cmyk()
    }

    /// The RGB value.
    pub fn rgb(&self) -> Rgb {
        self.values.rgb()
    }
}

/// A weighted reference to a spot color, used as a component in [`MixedColor`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ColorComponent {
    /// in range [0, 1]
    pub factor: UnitF64,
    /// the spot color being mixed in
    pub color: SpotColorId,
}

/// A color that is a weighted mixture of one or more spot colors.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MixedColor {
    /// The name.
    pub name: String,
    /// Whether this color knocks out colors below it.
    pub knockout: bool,
    /// How much this color covers those below it.
    pub opacity: UnitF64,
    /// How this color is put on those below it.
    pub blend_mode: BlendMode,
    /// The CMYK and RGB values, each given or computed from the components.
    pub values: MixedColorValues,
    /// The spot colors and their shares.
    pub components: Vec<ColorComponent>,
}

impl MixedColor {
    /// A mixed color with CMYK and RGB computed from `components`.
    pub fn new(name: impl Into<String>, components: Vec<ColorComponent>) -> Self {
        Self {
            name: name.into(),
            knockout: false,
            opacity: UnitF64::one(),
            blend_mode: BlendMode::Normal,
            values: MixedColorValues::Both {
                cmyk: Source::SpotColors,
                rgb: Source::SpotColors,
            },
            components,
        }
    }

    /// The CMYK value, given or computed from the components.
    pub fn cmyk(&self, color_set: &ColorSet) -> Cmyk {
        match self.values {
            MixedColorValues::Both { cmyk, .. } | MixedColorValues::RgbFromCmyk { cmyk } => {
                match cmyk {
                    Source::Given(cmyk) => cmyk,
                    Source::SpotColors => self.cmyk_from_spotcolors(color_set),
                }
            }
            MixedColorValues::CmykFromRgb { rgb } => match rgb {
                Source::Given(rgb) => rgb.into(),
                Source::SpotColors => self.rgb_from_spotcolors(color_set).into(),
            },
        }
    }

    /// The RGB value, given or computed from the components.
    pub fn rgb(&self, color_set: &ColorSet) -> Rgb {
        match self.values {
            MixedColorValues::Both { rgb, .. } | MixedColorValues::CmykFromRgb { rgb } => match rgb
            {
                Source::Given(rgb) => rgb,
                Source::SpotColors => self.rgb_from_spotcolors(color_set),
            },
            MixedColorValues::RgbFromCmyk { cmyk } => match cmyk {
                Source::Given(cmyk) => cmyk.into(),
                Source::SpotColors => self.cmyk_from_spotcolors(color_set).into(),
            },
        }
    }

    /// The components that resolve in `color_set`, with their spot colors.
    /// A removed component is skipped, as it is when written.
    fn resolved<'a>(
        &'a self,
        color_set: &'a ColorSet,
    ) -> impl Iterator<Item = (f64, &'a SpotColor)> {
        self.components.iter().filter_map(|component| {
            Some((
                component.factor.get(),
                color_set.spot_color(component.color)?,
            ))
        })
    }

    /// The CMYK value blended from the components.
    pub fn cmyk_from_spotcolors(&self, color_set: &ColorSet) -> Cmyk {
        let blend = |acc: UnitF64, factor: f64, other: UnitF64| {
            UnitF64::clamped_from(acc.get() + factor * other.get() * (1.0 - acc.get()))
        };
        self.resolved(color_set)
            .fold(Cmyk::default(), |cmyk, (factor, other)| {
                let other = other.cmyk();
                Cmyk {
                    c: blend(cmyk.c, factor, other.c),
                    m: blend(cmyk.m, factor, other.m),
                    y: blend(cmyk.y, factor, other.y),
                    k: blend(cmyk.k, factor, other.k),
                }
            })
    }

    /// The RGB value blended from the components.
    pub fn rgb_from_spotcolors(&self, color_set: &ColorSet) -> Rgb {
        let blend = |acc: UnitF64, factor: f64, other: UnitF64| {
            UnitF64::clamped_from(acc.get() * (1.0 - factor * (1.0 - other.get())))
        };
        self.resolved(color_set)
            .fold(Rgb::default(), |rgb, (factor, other)| {
                let other = other.rgb();
                Rgb {
                    r: blend(rgb.r, factor, other.r),
                    g: blend(rgb.g, factor, other.g),
                    b: blend(rgb.b, factor, other.b),
                }
            })
    }
}

/// Either a [`SpotColor`] or a [`MixedColor`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Color {
    /// A spot color.
    Spot(SpotColor),
    /// A mixed color.
    Mixed(MixedColor),
}

impl Color {
    /// The kind of this color.
    pub fn kind(&self) -> ColorKind {
        match self {
            Self::Spot(_) => ColorKind::Spot,
            Self::Mixed(_) => ColorKind::Mixed,
        }
    }

    /// The CMYK value. A mixed color's components are looked up in
    /// `color_set`.
    pub fn cmyk(&self, color_set: &ColorSet) -> Cmyk {
        match self {
            Self::Spot(color) => color.cmyk(),
            Self::Mixed(color) => color.cmyk(color_set),
        }
    }

    /// The RGB value. A mixed color's components are looked up in
    /// `color_set`.
    pub fn rgb(&self, color_set: &ColorSet) -> Rgb {
        match self {
            Self::Spot(color) => color.rgb(),
            Self::Mixed(color) => color.rgb(color_set),
        }
    }

    /// The name.
    pub fn name(&self) -> &str {
        match self {
            Self::Spot(color) => &color.name,
            Self::Mixed(color) => &color.name,
        }
    }

    /// The name, to change.
    pub fn name_mut(&mut self) -> &mut String {
        match self {
            Self::Spot(color) => &mut color.name,
            Self::Mixed(color) => &mut color.name,
        }
    }

    /// Sets whether this color knocks out colors below it.
    pub fn set_knockout(&mut self, knockout: bool) {
        match self {
            Self::Spot(color) => color.knockout = knockout,
            Self::Mixed(color) => color.knockout = knockout,
        }
    }

    /// How much this color covers those below it.
    pub fn opacity(&self) -> UnitF64 {
        match self {
            Self::Spot(color) => color.opacity,
            Self::Mixed(color) => color.opacity,
        }
    }

    /// Sets how much this color covers those below it.
    pub fn set_opacity(&mut self, opacity: UnitF64) {
        match self {
            Self::Spot(color) => color.opacity = opacity,
            Self::Mixed(color) => color.opacity = opacity,
        }
    }

    /// How this color is put on those below it.
    pub fn blend_mode(&self) -> BlendMode {
        match self {
            Self::Spot(color) => color.blend_mode,
            Self::Mixed(color) => color.blend_mode,
        }
    }

    /// Sets how this color is put on those below it.
    pub fn set_blend_mode(&mut self, blend_mode: BlendMode) {
        match self {
            Self::Spot(color) => color.blend_mode = blend_mode,
            Self::Mixed(color) => color.blend_mode = blend_mode,
        }
    }

    /// Whether this color knocks out colors below it.
    pub fn is_knockout(&self) -> bool {
        match self {
            Self::Spot(color) => color.knockout,
            Self::Mixed(color) => color.knockout,
        }
    }
}

impl From<SpotColor> for Color {
    fn from(value: SpotColor) -> Self {
        Self::Spot(value)
    }
}

impl From<MixedColor> for Color {
    fn from(value: MixedColor) -> Self {
        Self::Mixed(value)
    }
}

/// A color reference used by symbols: a regular color, registration black, or no color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SymbolColor {
    /// A reference to a map color.
    Color(ColorId),
    /// Registration black (prints on all separations).
    RegistrationBlack,
    /// No color (transparent).
    NoColor,
}

impl SymbolColor {
    /// The color this refers to, if it is a map color.
    pub fn id(&self) -> Option<ColorId> {
        match self {
            Self::Color(id) => Some(*id),
            Self::RegistrationBlack | Self::NoColor => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ColorComponent, MixedColor, SpotColor};
    use crate::{
        Result,
        colors::{Cmyk, ColorSet},
        utils::UnitF64,
    };

    #[test]
    fn a_removed_component_is_left_out_of_the_blend() -> Result<()> {
        let mut colors = ColorSet::new();
        let cyan = colors.push(SpotColor::new("Cyan", "C", Cmyk::new(1., 0., 0., 0.)?));
        let black = colors.push(SpotColor::new("Black", "K", Cmyk::new(0., 0., 0., 1.)?));
        let half = |color| ColorComponent {
            factor: UnitF64::clamped_from(0.5),
            color: colors
                .get(color)
                .and_then(|color| color.as_spot())
                .expect("a spot color was pushed"),
        };
        let components = vec![half(cyan), half(black)];
        let mixed = colors.push(MixedColor::new("Mix", components));
        assert_eq!(colors.cmyk(mixed), Some(Cmyk::new(0.5, 0., 0., 0.5)?));

        let _removed = colors.remove(black);

        assert_eq!(colors.cmyk(mixed), Some(Cmyk::new(0.5, 0., 0., 0.)?));
        Ok(())
    }
}
