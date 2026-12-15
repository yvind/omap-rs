use super::{
    Cmyk, ColorId, ColorKind, ColorSet, MixedColorValues, Rgb, Source, SpotColorId, SpotColorValues,
};
use crate::{Error, NonNegativeF64, OmapSection, Result};
use crate::{
    notes,
    utils::{UnitF64, parse_attr, parse_attr_raw, try_get_attr_raw},
};
use quick_xml::{
    Reader, Writer,
    events::{BytesEnd, BytesStart, BytesText, Event},
};

/// A named spot color with its own CMYK/RGB representation and screen parameters.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpotColor {
    /// The name.
    pub name: String,
    /// Whether this color knocks out colors below it.
    pub knockout: bool,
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

    pub(super) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        priority: usize,
    ) -> Result<()> {
        let cmyk = self.cmyk();
        writer.write_event(Event::Start(BytesStart::new("color").with_attributes([
            ("priority", priority.to_string().as_str()),
            ("name", self.name.as_str()),
            ("c", format!("{:.3}", cmyk.c.get()).as_str()),
            ("m", format!("{:.3}", cmyk.m.get()).as_str()),
            ("y", format!("{:.3}", cmyk.y.get()).as_str()),
            ("k", format!("{:.3}", cmyk.k.get()).as_str()),
            ("opacity", "1"),
        ])))?;
        writer.write_event(Event::Start(
            BytesStart::new("spotcolors")
                .with_attributes([("knockout", self.knockout.to_string().as_str())]),
        ))?;
        writer.write_event(Event::Start(BytesStart::new("namedcolor").with_attributes(
            [
                (
                    "screen_angle",
                    format!("{:.1}", self.screen_angle_deg).as_str(),
                ),
                (
                    "screen_frequency",
                    format!("{:.1}", self.screen_frequency.get()).as_str(),
                ),
            ],
        )))?;
        writer.write_event(Event::Text(BytesText::new(&self.spotcolor_name)))?;
        writer.write_event(Event::End(BytesEnd::new("namedcolor")))?;
        writer.write_event(Event::End(BytesEnd::new("spotcolors")))?;
        let (cmyk, rgb) = self.values.sides();
        super::write_sides(writer, cmyk.map(Source::Given), rgb.map(Source::Given))?;
        writer.write_event(Event::End(BytesEnd::new("color")))?;
        Ok(())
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

    pub(super) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        priority: usize,
        color_set: &ColorSet,
    ) -> Result<()> {
        let cmyk = self.cmyk(color_set);

        writer.write_event(Event::Start(BytesStart::new("color").with_attributes([
            ("priority", priority.to_string().as_str()),
            ("name", self.name.as_str()),
            ("c", format!("{:.3}", cmyk.c.get()).as_str()),
            ("m", format!("{:.3}", cmyk.m.get()).as_str()),
            ("y", format!("{:.3}", cmyk.y.get()).as_str()),
            ("k", format!("{:.3}", cmyk.k.get()).as_str()),
            ("opacity", "1"),
        ])))?;
        writer.write_event(Event::Start(
            BytesStart::new("spotcolors")
                .with_attributes([("knockout", self.knockout.to_string().as_str())]),
        ))?;

        for component in &self.components {
            if let Some(priority) = color_set.priority_of(component.color.into()) {
                writer.write_event(Event::Empty(BytesStart::new("component").with_attributes(
                    [
                        ("factor", format!("{:.3}", component.factor.get()).as_str()),
                        ("spotcolor", priority.to_string().as_str()),
                    ],
                )))?;
            }
        }
        writer.write_event(Event::End(BytesEnd::new("spotcolors")))?;
        let (cmyk, rgb) = self.values.sides();
        super::write_sides(writer, cmyk, rgb)?;
        writer.write_event(Event::End(BytesEnd::new("color")))?;
        Ok(())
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

/// A mixed color's component as the file stores it: (priority, factor).
pub(super) type UnresolvedComponent = (i32, f64);

impl Color {
    /// The color's priority, the color, and its components as (priority,
    /// factor). Components may name colors not yet read, so the set resolves
    /// them once it is read.
    #[expect(
        clippy::too_many_lines,
        reason = "color parsing follows the nested OMAP XML structure"
    )]
    pub(super) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        element: &BytesStart<'_>,
    ) -> Result<(usize, Self, Vec<UnresolvedComponent>)> {
        let mut name = String::new();
        let mut cmyk = Cmyk::default();
        let mut id = usize::MAX;

        for attr in element.attributes().filter_map(Result::ok) {
            match attr.key.local_name().as_ref() {
                "name" => {
                    if let Ok(n) = parse_attr::<String>(attr) {
                        name.push_str(&n);
                    }
                }
                "c" => {
                    cmyk.c = UnitF64::clamped_from(
                        parse_attr_raw(attr.value).unwrap_or_else(|_| cmyk.c.get()),
                    );
                }
                "m" => {
                    cmyk.m = UnitF64::clamped_from(
                        parse_attr_raw(attr.value).unwrap_or_else(|_| cmyk.m.get()),
                    );
                }
                "y" => {
                    cmyk.y = UnitF64::clamped_from(
                        parse_attr_raw(attr.value).unwrap_or_else(|_| cmyk.y.get()),
                    );
                }
                "k" => {
                    cmyk.k = UnitF64::clamped_from(
                        parse_attr_raw(attr.value).unwrap_or_else(|_| cmyk.k.get()),
                    );
                }
                "priority" => id = parse_attr_raw(attr.value).unwrap_or(id),
                _ => (),
            }
        }

        let mut is_spotcolor = false;
        // Where each value comes from; `None` if converted from the other.
        // Without `<cmyk>` or `<rgb>`, CMYK is given and RGB converted.
        let mut cmyk_side = Some(Source::Given(cmyk));
        let mut rgb_side = None;

        let mut spot_angle = 0.;
        let mut spot_frequency = 0.;
        let mut spotcolor_name = String::new();
        let mut spotcolor_components = Vec::new();
        let mut knockout = false;

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(bytes_start) => match bytes_start.local_name().as_ref() {
                    "cmyk" => {
                        if let Some(side) = bytes_start
                            .try_get_attribute("method")
                            .ok()
                            .flatten()
                            .and_then(|s| match s.value.as_ref() {
                                "custom" => Some(Some(Source::Given(cmyk))),
                                "spotcolor" => Some(Some(Source::SpotColors)),
                                "rgb" => Some(None),
                                _ => None,
                            })
                        {
                            cmyk_side = side;
                        }
                    }
                    "rgb" => {
                        if let Some(side) = bytes_start
                            .try_get_attribute("method")?
                            .map(|s| -> Result<Option<Option<Source<Rgb>>>> {
                                match s.value.as_ref() {
                                    "custom" => {
                                        let r = UnitF64::clamped_from(
                                            try_get_attr_raw(&bytes_start, "r")?.unwrap_or(0.),
                                        );
                                        let g = UnitF64::clamped_from(
                                            try_get_attr_raw(&bytes_start, "g")?.unwrap_or(0.),
                                        );
                                        let b = UnitF64::clamped_from(
                                            try_get_attr_raw(&bytes_start, "b")?.unwrap_or(0.),
                                        );
                                        Ok(Some(Some(Source::Given(Rgb { r, g, b }))))
                                    }
                                    "spotcolor" => Ok(Some(Some(Source::SpotColors))),
                                    "cmyk" => Ok(Some(None)),
                                    _ => Ok(None),
                                }
                            })
                            .transpose()?
                            .flatten()
                        {
                            rgb_side = side;
                        }
                    }
                    "spotcolors" => {
                        knockout = try_get_attr_raw(&bytes_start, "knockout")
                            .ok()
                            .flatten()
                            .unwrap_or(false);

                        loop {
                            match reader.read_event_into(&mut buf)? {
                                Event::Start(bytes_start) => {
                                    // if the next event is called namedcolor we've got a new spotcolor
                                    match bytes_start.local_name().as_ref() {
                                        "namedcolor" => {
                                            is_spotcolor = true;
                                            spot_angle =
                                                try_get_attr_raw(&bytes_start, "screen_angle")
                                                    .ok()
                                                    .flatten()
                                                    .unwrap_or(0.);
                                            spot_frequency =
                                                try_get_attr_raw(&bytes_start, "screen_frequency")
                                                    .ok()
                                                    .flatten()
                                                    .unwrap_or(0.);
                                            spotcolor_name = notes::parse(reader)?;
                                        }
                                        // Components may reference colors not yet read, so
                                        // they are resolved once the whole set is parsed.
                                        "component" => {
                                            let factor = try_get_attr_raw(&bytes_start, "factor")?
                                                .unwrap_or(0.);

                                            let spotcolor_id =
                                                try_get_attr_raw(&bytes_start, "spotcolor")?
                                                    .unwrap_or(-1);
                                            spotcolor_components.push((spotcolor_id, factor));
                                        }
                                        _ => (),
                                    }
                                }
                                Event::End(bytes_end)
                                    if bytes_end.local_name().as_ref() == "spotcolors" =>
                                {
                                    break;
                                }
                                Event::Eof => {
                                    return Err(Error::UnexpectedEof(OmapSection::Color));
                                }
                                _ => (),
                            }
                        }
                    }
                    _ => (),
                },
                Event::End(bytes_end) if bytes_end.local_name().as_ref() == "color" => {
                    break;
                }
                Event::Eof => return Err(Error::UnexpectedEof(OmapSection::Color)),
                _ => (),
            }
        }

        if id == usize::MAX {
            return Err(Error::MissingColorId);
        }

        if is_spotcolor {
            // A spot color has no components. Use the file's CMYK value, and
            // convert RGB from it.
            let cmyk_side = cmyk_side.map(|side| match side {
                Source::Given(given) => given,
                Source::SpotColors => cmyk,
            });
            let rgb_side = rgb_side.and_then(|side| match side {
                Source::Given(given) => Some(given),
                Source::SpotColors => None,
            });

            let color = SpotColor {
                name,
                knockout,
                values: SpotColorValues::from_sides(cmyk_side, rgb_side, cmyk),
                spotcolor_name,
                screen_frequency: NonNegativeF64::clamped_from(spot_frequency),
                screen_angle_deg: spot_angle,
            };
            Ok((id, color.into(), Vec::new()))
        } else {
            // Without components, handle it as a spot color.
            let no_components = spotcolor_components.is_empty();
            let cmyk_side = cmyk_side.map(|side| match side {
                Source::SpotColors if no_components => Source::Given(cmyk),
                side => side,
            });
            let rgb_side =
                rgb_side.filter(|side| !(no_components && matches!(side, Source::SpotColors)));

            let color = MixedColor {
                name,
                knockout,
                values: MixedColorValues::from_sides(cmyk_side, rgb_side, Source::Given(cmyk)),
                components: Vec::new(),
            };
            Ok((id, color.into(), spotcolor_components))
        }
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
    /// Create a `SymbolColor` from a file color index.
    /// -1 or missing => `NoColor`, -900 => `RegistrationBlack`, >= 0 => Color lookup.
    pub fn from_index(index: i32, color_set: &ColorSet) -> Self {
        match index {
            -900 => Self::RegistrationBlack,
            i if i >= 0 => match color_set.find_by_priority(i as usize) {
                Some(color) => Self::Color(color.id()),
                None => Self::NoColor,
            },
            _ => Self::NoColor,
        }
    }

    /// Get the priority index of this color in the color set.
    /// Returns -1 for `NoColor`, -900 for `RegistrationBlack`.
    pub fn priority(&self, color_set: &ColorSet) -> i32 {
        match self {
            Self::Color(id) => color_set.priority_of(*id).map_or(-1, |p| p as i32),
            Self::RegistrationBlack => -900,
            Self::NoColor => -1,
        }
    }

    /// The color this refers to, if it is a map color still in `color_set`.
    pub fn id(&self) -> Option<ColorId> {
        match self {
            Self::Color(id) => Some(*id),
            Self::RegistrationBlack | Self::NoColor => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use quick_xml::{Reader, Writer, events::Event};

    use super::{Color, ColorComponent, MixedColor, SpotColor};
    use crate::{
        Result,
        colors::{Cmyk, ColorSet, MixedColorValues, Rgb, Source, SpotColorValues},
        utils::UnitF64,
    };

    fn cmyk() -> Result<Cmyk> {
        Cmyk::new(0.1, 0.2, 0.3, 0.4)
    }

    fn rgb() -> Result<Rgb> {
        Ok(Rgb {
            r: 0.5.try_into()?,
            g: 0.25.try_into()?,
            b: 0.75.try_into()?,
        })
    }

    fn parse_set(colors: &str) -> Result<ColorSet> {
        let xml = format!(r#"<colors count="2">{colors}</colors>"#);
        let mut reader = Reader::from_str(&xml);
        reader.config_mut().expand_empty_elements = true;
        let Event::Start(start) = reader.read_event()? else {
            panic!("expected colors start");
        };
        ColorSet::parse(&mut reader, &start)
    }

    fn spot_xml(cmyk_method: &str, rgb_method: &str) -> String {
        format!(
            r#"<color priority="0" name="Spot" c="0.1" m="0.2" y="0.3" k="0.4"><spotcolors knockout="false"><namedcolor screen_angle="0" screen_frequency="0">S</namedcolor></spotcolors><cmyk method="{cmyk_method}"/><rgb method="{rgb_method}" r="0.5" g="0.25" b="0.75"/></color>"#
        )
    }

    fn mixed_xml(cmyk_method: &str, rgb_method: &str, component: bool) -> String {
        let component = if component {
            r#"<component factor="1" spotcolor="0"/>"#
        } else {
            ""
        };
        format!(
            r#"<color priority="1" name="Mixed" c="0.1" m="0.2" y="0.3" k="0.4"><spotcolors knockout="false">{component}</spotcolors><cmyk method="{cmyk_method}"/><rgb method="{rgb_method}" r="0.5" g="0.25" b="0.75"/></color>"#
        )
    }

    fn spot_values(cmyk_method: &str, rgb_method: &str) -> Result<SpotColorValues> {
        let set = parse_set(&spot_xml(cmyk_method, rgb_method))?;
        let Some(Color::Spot(color)) = set.values().next() else {
            panic!("expected a spot color");
        };
        Ok(color.values)
    }

    fn mixed_values(
        cmyk_method: &str,
        rgb_method: &str,
        component: bool,
    ) -> Result<MixedColorValues> {
        let colors = format!(
            "{}{}",
            spot_xml("custom", "cmyk"),
            mixed_xml(cmyk_method, rgb_method, component)
        );
        let set = parse_set(&colors)?;
        let Some(Color::Mixed(color)) = set.values().nth(1) else {
            panic!("expected a mixed color");
        };
        Ok(color.values)
    }

    #[test]
    fn spot_color_methods_parse_to_values() -> Result<()> {
        let (cmyk, rgb) = (cmyk()?, rgb()?);
        for (cmyk_method, rgb_method, expected) in [
            ("custom", "custom", SpotColorValues::Both { cmyk, rgb }),
            ("custom", "cmyk", SpotColorValues::RgbFromCmyk { cmyk }),
            ("rgb", "custom", SpotColorValues::CmykFromRgb { rgb }),
            // Values that cannot be computed fall back to the file's CMYK value.
            ("rgb", "cmyk", SpotColorValues::RgbFromCmyk { cmyk }),
            (
                "spotcolor",
                "spotcolor",
                SpotColorValues::RgbFromCmyk { cmyk },
            ),
            ("spotcolor", "custom", SpotColorValues::Both { cmyk, rgb }),
            ("rgb", "spotcolor", SpotColorValues::RgbFromCmyk { cmyk }),
        ] {
            assert_eq!(
                spot_values(cmyk_method, rgb_method)?,
                expected,
                "cmyk {cmyk_method}, rgb {rgb_method}"
            );
        }
        Ok(())
    }

    #[test]
    fn mixed_color_methods_parse_to_values() -> Result<()> {
        let cmyk = Source::Given(cmyk()?);
        for (cmyk_method, rgb_method, component, expected) in [
            (
                "spotcolor",
                "spotcolor",
                true,
                MixedColorValues::Both {
                    cmyk: Source::SpotColors,
                    rgb: Source::SpotColors,
                },
            ),
            (
                "rgb",
                "spotcolor",
                true,
                MixedColorValues::CmykFromRgb {
                    rgb: Source::SpotColors,
                },
            ),
            (
                "spotcolor",
                "cmyk",
                true,
                MixedColorValues::RgbFromCmyk {
                    cmyk: Source::SpotColors,
                },
            ),
            ("rgb", "cmyk", true, MixedColorValues::RgbFromCmyk { cmyk }),
            // Without components, it falls back as a spot color does.
            (
                "spotcolor",
                "spotcolor",
                false,
                MixedColorValues::RgbFromCmyk { cmyk },
            ),
            (
                "rgb",
                "spotcolor",
                false,
                MixedColorValues::RgbFromCmyk { cmyk },
            ),
        ] {
            assert_eq!(
                mixed_values(cmyk_method, rgb_method, component)?,
                expected,
                "cmyk {cmyk_method}, rgb {rgb_method}, component {component}"
            );
        }
        Ok(())
    }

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

    #[test]
    fn values_survive_a_write_and_parse() -> Result<()> {
        let (cmyk, rgb) = (cmyk()?, rgb()?);
        let mut colors = ColorSet::new();
        for values in [
            SpotColorValues::Both { cmyk, rgb },
            SpotColorValues::RgbFromCmyk { cmyk },
            SpotColorValues::CmykFromRgb { rgb },
        ] {
            let mut color = SpotColor::new("Spot", "S", cmyk);
            color.values = values;
            let _id = colors.push(color);
        }
        let spot = colors
            .find_by_priority(0)
            .and_then(|entry| entry.as_spot())
            .expect("the first color is a spot color");
        for values in [
            MixedColorValues::Both {
                cmyk: Source::SpotColors,
                rgb: Source::Given(rgb),
            },
            MixedColorValues::Both {
                cmyk: Source::Given(cmyk),
                rgb: Source::SpotColors,
            },
            MixedColorValues::RgbFromCmyk {
                cmyk: Source::SpotColors,
            },
            MixedColorValues::CmykFromRgb {
                rgb: Source::SpotColors,
            },
            MixedColorValues::CmykFromRgb {
                rgb: Source::Given(rgb),
            },
        ] {
            let mut color = MixedColor::new(
                "Mixed",
                vec![ColorComponent {
                    factor: UnitF64::one(),
                    color: spot,
                }],
            );
            color.values = values;
            let _id = colors.push(color);
        }

        let mut writer = Writer::new(Vec::new());
        colors.write(&mut writer)?;
        let xml = String::from_utf8(writer.into_inner())?;
        let mut reader = Reader::from_str(&xml);
        reader.config_mut().expand_empty_elements = true;
        let Event::Start(start) = reader.read_event()? else {
            panic!("expected colors start");
        };
        let parsed = ColorSet::parse(&mut reader, &start)?;

        assert_eq!(parsed.len(), colors.len());
        for (written, read) in colors.values().zip(parsed.values()) {
            match (written, read) {
                (Color::Mixed(written), Color::Mixed(read)) => {
                    // A read set issues new handles, so compare what each
                    // component's handle points at.
                    let components = |set: &ColorSet, mixed: &MixedColor| {
                        mixed
                            .components
                            .iter()
                            .map(|component| {
                                (component.factor, set.priority_of(component.color.into()))
                            })
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(components(&colors, written), components(&parsed, read));
                    let without_components = |mixed: &MixedColor| MixedColor {
                        components: Vec::new(),
                        ..mixed.clone()
                    };
                    assert_eq!(without_components(written), without_components(read));
                }
                _ => assert_eq!(written, read),
            }
        }
        Ok(())
    }
}
