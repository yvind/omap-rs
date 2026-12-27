//! Colors: type 9 parameter strings for colors and type 10 for spot color
//! separations.
//!
//! The file names a color by its number, not by its position. The order of
//! the color records is the drawing order, top first, which becomes the
//! colors' priority. Separations become spot colors, placed after every
//! color and sorted by number, as Mapper does; colors become mixed colors of
//! those spot colors.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use crate::colors::{
    BlendMode, Cmyk, Color, ColorComponent, ColorId, ColorSet, MixedColor, MixedColorValues,
    Source, SpotColor, SpotColorId, SpotColorValues, SymbolColor,
};
use crate::ocd::strings::{self, ParameterString, kind};
use crate::ocd::{Error, Result};
use crate::references::own_colors;
use crate::symbols::SymbolSet;
use crate::warning::{Issue, Warning, Warnings};
use crate::{NonNegativeF64, UnitF64};

/// The name Mapper and OCAD give the registration color.
const REGISTRATION_BLACK: &str = "Registration black";

/// The names of the blend modes.
const NORMAL: &str = "Normal";
const MULTIPLY: &str = "Multiply";

/// How far CMYK may differ from the one its spot colors make and still be
/// taken as made by them: half a percent.
const CMYK_TOLERANCE: f64 = 0.005;

/// The file's color numbers, and the colors they name.
#[derive(Debug, Default)]
pub(super) struct ColorNumbers(HashMap<i32, SymbolColor>);

impl ColorNumbers {
    /// The color `number` names. A number the file does not define is no
    /// color, and is reported once.
    pub(super) fn get(&self, number: i32, warnings: &mut Warnings) -> SymbolColor {
        if let Some(color) = self.0.get(&number) {
            return *color;
        }
        warnings.add(Warning::UnknownColor(number));
        SymbolColor::NoColor
    }
}

/// Read the color set from the file's parameter strings.
pub(super) fn read_colors(
    strings: &[ParameterString],
    warnings: &mut Warnings,
) -> (ColorSet, ColorNumbers) {
    let mut separations: Vec<(i32, SpotColor)> = strings
        .iter()
        .filter(|string| string.kind == kind::SPOT_COLOR)
        .filter_map(read_separation)
        .collect();
    separations.sort_by_key(|(number, _)| *number);

    let mut colors = ColorSet::new();
    let mut spots = SpotIds::new();
    for (_, color) in separations {
        let name = color.spotcolor_name.clone();
        let id = SpotColorId(colors.push(color).0);
        spots.entry(name).or_insert(id);
    }
    let mut numbers = ColorNumbers::default();
    let separation_count = colors.len();
    for string in strings.iter().filter(|string| string.kind == kind::COLOR) {
        let Some((number, mut color, cmyk)) = read_color(string, &spots, warnings) else {
            continue;
        };
        let read = if is_registration_black(&color, cmyk, separation_count) {
            SymbolColor::RegistrationBlack
        } else {
            if !color.components.is_empty() && cmyk_close(cmyk, color.cmyk_from_spotcolors(&colors))
            {
                color.values = MixedColorValues::Both {
                    cmyk: Source::SpotColors,
                    rgb: Source::SpotColors,
                };
            }
            SymbolColor::Color(colors.push(color))
        };
        numbers.0.insert(number, read);
    }
    // The spot colors go below all others.
    colors
        .0
        .sort_by_key(|color| matches!(color, Color::Spot(_)));
    (colors, numbers)
}

/// The separations by name.
type SpotIds = HashMap<String, SpotColorId>;

fn cmyk_close(a: Cmyk, b: Cmyk) -> bool {
    [(a.c, b.c), (a.m, b.m), (a.y, b.y), (a.k, b.k)]
        .into_iter()
        .all(|(a, b)| (a.get() - b.get()).abs() <= CMYK_TOLERANCE)
}

/// A percentage field as a fraction, if it is a percentage.
fn percent(value: &str) -> Option<UnitF64> {
    strings::number(value)
        .filter(|value| (0.0..=100.0).contains(value))
        .map(|value| UnitF64::clamped_from(value / 100.))
}

/// Set the CMYK channel `code` names, if it names one.
fn set_channel(cmyk: &mut Cmyk, code: char, value: &str) {
    let Some(value) = percent(value) else {
        return;
    };
    match code {
        'c' => cmyk.c = value,
        'm' => cmyk.m = value,
        'y' => cmyk.y = value,
        'k' => cmyk.k = value,
        _ => (),
    }
}

/// A separation and its number.
fn read_separation(string: &ParameterString) -> Option<(i32, SpotColor)> {
    let name = string.first();
    let mut number = None;
    let mut cmyk = Cmyk::default();
    // Mapper's defaults for a separation that states no screen.
    let mut screen_angle_deg = 45.;
    let mut screen_frequency = 150.;
    for (code, value) in string.fields() {
        match code {
            'n' => number = value.trim().parse().ok(),
            'c' | 'm' | 'y' | 'k' => set_channel(&mut cmyk, code, value),
            'f' => {
                if let Some(tenths) = number_at_least_zero(value) {
                    screen_frequency = tenths / 10.;
                }
            }
            'a' => {
                if let Some(angle) = number_at_least_zero(value) {
                    screen_angle_deg = angle;
                }
            }
            _ => (),
        }
    }
    let mut color = SpotColor::new(name, name, cmyk);
    color.screen_angle_deg = screen_angle_deg;
    color.screen_frequency = NonNegativeF64::clamped_from(screen_frequency);
    Some((number?, color))
}

fn number_at_least_zero(value: &str) -> Option<f64> {
    strings::number(value).filter(|value| *value >= 0.)
}

/// Whether a color is the registration color: so named with full black, or a
/// full share of every separation with full CMYK, as Mapper decides.
fn is_registration_black(color: &MixedColor, cmyk: Cmyk, separation_count: usize) -> bool {
    let full = |channel: UnitF64| channel.get() >= 1.;
    // Mapper writes it with full CMYK, so full black is enough.
    (full(cmyk.k) && color.name == REGISTRATION_BLACK)
        || (!color.components.is_empty()
            && color.components.len() == separation_count
            && full(cmyk.c)
            && full(cmyk.m)
            && full(cmyk.y)
            && full(cmyk.k)
            && color.components.iter().all(|share| full(share.factor)))
}

/// A color, its number and the CMYK the file gives it.
fn read_color(
    string: &ParameterString,
    spots: &SpotIds,
    warnings: &mut Warnings,
) -> Option<(i32, MixedColor, Cmyk)> {
    let mut number = None;
    let mut cmyk = Cmyk::default();
    let mut opacity = UnitF64::one();
    let mut blend_mode = BlendMode::Normal;
    let mut overprint = false;
    let mut components = Vec::new();
    let mut separation_name = None;
    for (code, value) in string.fields() {
        match code {
            'n' => number = value.trim().parse().ok(),
            'c' | 'm' | 'y' | 'k' => set_channel(&mut cmyk, code, value),
            'o' => overprint = value.trim().parse::<i32>().is_ok_and(|o| o != 0),
            't' => opacity = percent(value).unwrap_or(opacity),
            'b' => {
                blend_mode = match value.trim() {
                    "" | NORMAL => BlendMode::Normal,
                    MULTIPLY => BlendMode::Multiply,
                    _ => {
                        warnings.map(Issue::UnknownBlendMode);
                        BlendMode::Normal
                    }
                }
            }
            's' => separation_name = Some(value),
            'p' => {
                // A share belongs to the separation named just before it.
                let Some(&color) = separation_name.take().and_then(|name| spots.get(name)) else {
                    continue;
                };
                let factor = UnitF64::clamped_from(strings::number(value).unwrap_or(0.) / 100.);
                components.push(ColorComponent { factor, color });
            }
            _ => (),
        }
    }
    let mut color = MixedColor::new(string.first(), components);
    color.opacity = opacity;
    color.blend_mode = blend_mode;
    color.knockout = !overprint;
    color.values = MixedColorValues::RgbFromCmyk {
        cmyk: Source::Given(cmyk),
    };
    Some((number?, color, cmyk))
}

/// The number registration black is written under, whether or not it is
/// used; the colors of the set are numbered from 1.
const REGISTRATION_NUMBER: u16 = 0;

/// How a map's colors are written: which are colors, which only
/// separations, and the numbers symbols name them by.
pub(super) struct ColorWriter {
    numbers: HashMap<ColorId, u16>,
    registration_used: Cell<bool>,
}

impl ColorWriter {
    /// Number the colors of `colors`.
    ///
    /// Every color is written as a color, except the spot colors after the
    /// last mixed color that no symbol uses: as Mapper writes them, and as
    /// reading leaves the separations of a file, they are only separations.
    pub(super) fn new(colors: &ColorSet, symbols: &SymbolSet) -> Result<Self> {
        let used: HashSet<ColorId> = symbols.values().flat_map(own_colors).collect();
        let first_trailing_spot = colors
            .values()
            .enumerate()
            .filter(|(_, color)| matches!(color, Color::Mixed(_)))
            .last()
            .map_or(0, |(last_mixed, _)| last_mixed + 1);
        let mut numbers = HashMap::new();
        let mut next = REGISTRATION_NUMBER + 1;
        for (position, entry) in colors.iter().enumerate() {
            let only_separation = position >= first_trailing_spot && !used.contains(&entry.id());
            if only_separation {
                continue;
            }
            numbers.insert(entry.id(), next);
            next = next.checked_add(1).ok_or(Error::TooMany("colors"))?;
        }
        Ok(Self {
            numbers,
            registration_used: Cell::new(false),
        })
    }

    /// The number `color` is written under, or `None` for no color.
    pub(super) fn number(&self, color: SymbolColor) -> Option<u16> {
        match color {
            SymbolColor::Color(id) => self.numbers.get(&id).copied(),
            SymbolColor::RegistrationBlack => {
                self.registration_used.set(true);
                Some(REGISTRATION_NUMBER)
            }
            SymbolColor::NoColor => None,
        }
    }

    /// The red, green and blue of every color, by its number. A lower number is
    /// above a higher one.
    pub(super) fn rgb(&self, colors: &ColorSet) -> Vec<[f64; 3]> {
        let mut rgb = vec![[0.; 3]; self.numbers.len() + 1];
        for (id, number) in &self.numbers {
            if let (Some(slot), Some(color)) = (rgb.get_mut(usize::from(*number)), colors.rgb(*id))
            {
                *slot = [color.r.get(), color.g.get(), color.b.get()];
            }
        }
        rgb
    }

    /// The color and separation records, once the symbols have asked for
    /// every number they need.
    pub(super) fn strings(&self, colors: &ColorSet) -> Vec<ParameterString> {
        let separations: Vec<&SpotColor> = colors
            .values()
            .filter_map(|color| match color {
                Color::Spot(spot) => Some(spot),
                Color::Mixed(_) => None,
            })
            .collect();
        let mut strings = Vec::new();
        if self.registration_used.get() {
            let full = Cmyk {
                c: UnitF64::one(),
                m: UnitF64::one(),
                y: UnitF64::one(),
                k: UnitF64::one(),
            };
            let mut string = color_string(REGISTRATION_BLACK, REGISTRATION_NUMBER, full);
            string.push('o', 1);
            string.push('t', 100);
            for separation in &separations {
                string.push('s', &separation.spotcolor_name);
                string.push('p', 100);
            }
            strings.push(string);
        }
        for entry in colors.iter() {
            let Some(&number) = self.numbers.get(&entry.id()) else {
                continue;
            };
            let cmyk = entry.cmyk(colors);
            let mut string = color_string(entry.name(), number, cmyk);
            push_drawing(&mut string, entry.color());
            match entry.color() {
                Color::Spot(spot) => {
                    string.push('s', &spot.spotcolor_name);
                    string.push('p', 100);
                }
                Color::Mixed(mixed) => {
                    for component in &mixed.components {
                        if let Some(spot) = colors.spot_color(component.color) {
                            string.push('s', &spot.spotcolor_name);
                            string.push('p', as_percent(component.factor.get()));
                        }
                    }
                }
            }
            strings.push(string);
        }
        for (number, separation) in separations.into_iter().enumerate() {
            let cmyk = separation.cmyk();
            let mut string = ParameterString::new(kind::SPOT_COLOR, &separation.spotcolor_name);
            string.push('n', number);
            string.push('v', 1);
            push_cmyk(&mut string, cmyk);
            string.push('f', tenths(separation.screen_frequency.get() * 10.));
            string.push('a', tenths(separation.screen_angle_deg));
            strings.push(string);
        }
        strings
    }
}

/// Report colors whose RGB is given beside their CMYK, as only the CMYK is
/// written.
pub(super) fn warn_about_rgb(colors: &ColorSet, warnings: &mut Warnings) {
    let has_own_rgb = |color: &Color| match color {
        Color::Spot(spot) => matches!(spot.values, SpotColorValues::Both { .. }),
        Color::Mixed(mixed) => matches!(
            mixed.values,
            MixedColorValues::Both {
                rgb: Source::Given(_),
                ..
            }
        ),
    };
    if colors.values().any(has_own_rgb) {
        warnings.map(Issue::RgbOfColors);
    }
}

fn color_string(name: &str, number: u16, cmyk: Cmyk) -> ParameterString {
    let mut string = ParameterString::new(kind::COLOR, name);
    string.push('n', number);
    push_cmyk(&mut string, cmyk);
    string
}

/// How the color is drawn over those below it.
fn push_drawing(string: &mut ParameterString, color: &Color) {
    string.push('o', i32::from(!color.is_knockout()));
    string.push('t', as_percent(color.opacity().get()));
    string.push(
        'b',
        match color.blend_mode() {
            BlendMode::Normal => NORMAL,
            BlendMode::Multiply => MULTIPLY,
        },
    );
}

fn push_cmyk(string: &mut ParameterString, cmyk: Cmyk) {
    string.push('c', as_percent(cmyk.c.get()));
    string.push('m', as_percent(cmyk.m.get()));
    string.push('y', as_percent(cmyk.y.get()));
    string.push('k', as_percent(cmyk.k.get()));
}

/// A fraction as a percentage, to a tenth of a percent.
fn as_percent(fraction: f64) -> String {
    tenths(fraction * 100.)
}

/// A number to a tenth, without a trailing `.0`.
fn tenths(value: f64) -> String {
    let tenths = (value * 10.).round() / 10.;
    if tenths.fract() == 0. {
        format!("{tenths:.0}")
    } else {
        format!("{tenths:.1}")
    }
}

#[cfg(test)]
mod tests {
    use crate::colors::{ColorSet, SymbolColor};
    use crate::ocd::Result;

    #[test]
    fn a_spot_color_a_symbol_cannot_use_is_only_a_separation() -> Result<()> {
        use crate::colors::{Cmyk, MixedColor, SpotColor};
        let mut colors = ColorSet::new();
        let middle = colors.push(SpotColor::new("Middle", "Middle", Cmyk::default()));
        let mixed = colors.push(MixedColor::new("Mixed", Vec::new()));
        let trailing = colors.push(SpotColor::new("Trailing", "Trailing", Cmyk::default()));
        let writer = super::ColorWriter::new(&colors, &crate::symbols::SymbolSet::new(""))?;
        assert_eq!(writer.number(SymbolColor::Color(middle)), Some(1));
        assert_eq!(writer.number(SymbolColor::Color(mixed)), Some(2));
        assert_eq!(writer.number(SymbolColor::Color(trailing)), None);
        assert_eq!(writer.number(SymbolColor::NoColor), None);
        Ok(())
    }

    #[test]
    fn a_color_keeps_its_opacity_and_blend_mode() -> Result<()> {
        use crate::UnitF64;
        use crate::colors::{BlendMode, MixedColor};
        let mut colors = ColorSet::new();
        let mut color = MixedColor::new("Glass", Vec::new());
        color.opacity = UnitF64::clamped_from(0.4);
        color.blend_mode = BlendMode::Multiply;
        let _id = colors.push(color);

        let strings =
            super::ColorWriter::new(&colors, &crate::symbols::SymbolSet::new(""))?.strings(&colors);
        let (read, _) = super::read_colors(&strings, &mut crate::warning::Warnings::default());

        let color = read.values().next();
        let drawn = color.map(|color| (color.opacity(), color.blend_mode()));
        let expected = (UnitF64::clamped_from(0.4), BlendMode::Multiply);
        assert_eq!(drawn, Some(expected));
        Ok(())
    }
}
