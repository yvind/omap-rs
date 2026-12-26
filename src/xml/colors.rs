//! The `<colors>` section: the color set in priority order.

use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

use crate::NonNegativeF64;
use crate::arena::Arena;
use crate::colors::{
    BlendMode, Cmyk, Color, ColorComponent, ColorId, ColorSet, ColorValues, MixedColor,
    MixedColorValues, Rgb, Source, SpotColor, SpotColorValues, SymbolColor,
};
use crate::utils::UnitF64;
use crate::xml::attrs::{parse_attr, parse_attr_raw, try_get_attr_raw};
use crate::xml::read_text;
use crate::xml::units::rounded;
use crate::xml::{Error, Result, Section};

/// The colors read from a file, in the order of the file. Symbols refer to a
/// color by its place there, whatever its priority.
#[derive(Debug, Default)]
pub(in crate::xml) struct FileColors(Vec<ColorId>);

impl FileColors {
    /// The color at `index` in the file.
    pub(in crate::xml) fn get(&self, index: i32) -> Option<ColorId> {
        self.0.get(usize::try_from(index).ok()?).copied()
    }
}

impl ColorSet {
    /// Reads the colors, which the set orders by priority, and their order in
    /// the file. The two are the same unless the file's priorities are unusual.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        element: &BytesStart<'_>,
    ) -> Result<(Self, FileColors)> {
        let num_colors = try_get_attr_raw(element, "count")?.ok_or(Error::ColorError)?;
        let mut colors_and_components = Vec::with_capacity(num_colors);

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(bytes_start) => {
                    if matches!(bytes_start.local_name().as_ref(), "color") {
                        colors_and_components.push(Color::parse(reader, &bytes_start)?);
                    }
                }
                Event::End(bytes_end) => {
                    if matches!(bytes_end.local_name().as_ref(), "colors") {
                        break;
                    }
                }
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::ColorSet));
                }
                _ => (),
            }
        }

        let mut colors_and_components: Vec<_> =
            colors_and_components.into_iter().enumerate().collect();
        colors_and_components.sort_by_key(|(_, (priority, _, _))| *priority);
        let mut color_set = Self(Arena::with_capacity(colors_and_components.len()));
        let mut by_index = Vec::with_capacity(colors_and_components.len());
        let mut by_priority = Vec::with_capacity(colors_and_components.len());
        let mut all_components = Vec::with_capacity(colors_and_components.len());
        for (index, (priority, color, components)) in colors_and_components {
            let id = color_set.push(color);
            by_index.push((index, id));
            by_priority.push((priority, id));
            all_components.push(components);
        }
        by_index.sort_by_key(|&(index, _)| index);
        let file_colors = FileColors(by_index.into_iter().map(|(_, id)| id).collect());
        // Unlike a symbol, a mixed color refers to its components by priority.
        let color_of = |priority: i32| {
            let priority = usize::try_from(priority).ok()?;
            let found = by_priority.binary_search_by_key(&priority, |&(p, _)| p);
            Some(by_priority[found.ok()?].1)
        };

        for (position, components) in all_components.into_iter().enumerate() {
            if components.is_empty() {
                continue;
            }
            let resolved: Vec<ColorComponent> = components
                .into_iter()
                .filter_map(|(priority, factor)| {
                    let color = color_set.get(color_of(priority)?)?.as_spot()?;
                    Some(ColorComponent {
                        factor: UnitF64::clamped_from(factor),
                        color,
                    })
                })
                .collect();
            if let Some(Color::Mixed(color)) = color_set.color_by_priority_mut(position) {
                color.components = resolved;
            }
        }

        Ok((color_set, file_colors))
    }

    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        writer.write_event(Event::Start(
            BytesStart::new("colors").with_attributes([("count", self.len().to_string().as_str())]),
        ))?;
        writer.get_mut().write_all(b"\n".as_slice())?;
        for (priority, color) in self.values().enumerate() {
            match color {
                Color::Spot(color) => color.write(writer, priority)?,
                Color::Mixed(color) => color.write(writer, priority, self)?,
            }
            writer.get_mut().write_all(b"\n".as_slice())?;
        }
        writer.write_event(Event::End(BytesEnd::new("colors")))?;
        Ok(())
    }
}

/// A mixed color's component as the file stores it: (priority, factor).
pub(in crate::xml) type UnresolvedComponent = (i32, f64);

impl Color {
    /// The color's priority, the color, and its components as (priority,
    /// factor). Components may name colors not yet read, so the set resolves
    /// them once it is read.
    #[expect(
        clippy::too_many_lines,
        reason = "color parsing follows the nested OMAP XML structure"
    )]
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut Reader<R>,
        element: &BytesStart<'_>,
    ) -> Result<(usize, Self, Vec<UnresolvedComponent>)> {
        let mut name = String::new();
        let mut cmyk = Cmyk::default();
        let mut id = usize::MAX;
        let mut opacity = UnitF64::one();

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
                "opacity" => {
                    opacity = UnitF64::clamped_from(
                        parse_attr_raw(attr.value).unwrap_or_else(|_| opacity.get()),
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
                                            spotcolor_name = read_text(reader)?;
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
                                    return Err(Error::UnexpectedEof(Section::Color));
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
                Event::Eof => return Err(Error::UnexpectedEof(Section::Color)),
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
                opacity,
                blend_mode: BlendMode::Normal,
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
                opacity,
                blend_mode: BlendMode::Normal,
                values: MixedColorValues::from_sides(cmyk_side, rgb_side, Source::Given(cmyk)),
                components: Vec::new(),
            };
            Ok((id, color.into(), spotcolor_components))
        }
    }
}

impl SpotColor {
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        priority: usize,
    ) -> Result<()> {
        let cmyk = self.cmyk();
        writer.write_event(Event::Start(BytesStart::new("color").with_attributes([
            ("priority", priority.to_string().as_str()),
            ("name", self.name.as_str()),
            ("c", rounded(cmyk.c.get(), 6).to_string().as_str()),
            ("m", rounded(cmyk.m.get(), 6).to_string().as_str()),
            ("y", rounded(cmyk.y.get(), 6).to_string().as_str()),
            ("k", rounded(cmyk.k.get(), 6).to_string().as_str()),
            ("opacity", self.opacity.get().to_string().as_str()),
        ])))?;
        writer.write_event(Event::Start(
            BytesStart::new("spotcolors")
                .with_attributes([("knockout", self.knockout.to_string().as_str())]),
        ))?;
        writer.write_event(Event::Start(BytesStart::new("namedcolor").with_attributes(
            [
                ("screen_angle", self.screen_angle_deg.to_string().as_str()),
                (
                    "screen_frequency",
                    self.screen_frequency.get().to_string().as_str(),
                ),
            ],
        )))?;
        writer.write_event(Event::Text(BytesText::new(&self.spotcolor_name)))?;
        writer.write_event(Event::End(BytesEnd::new("namedcolor")))?;
        writer.write_event(Event::End(BytesEnd::new("spotcolors")))?;
        let (cmyk, rgb) = self.values.sides();
        write_sides(
            writer,
            cmyk.map(Source::Given),
            rgb.map(Source::Given),
            self.rgb(),
        )?;
        writer.write_event(Event::End(BytesEnd::new("color")))?;
        Ok(())
    }
}

impl MixedColor {
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        priority: usize,
        color_set: &ColorSet,
    ) -> Result<()> {
        let cmyk = self.cmyk(color_set);

        writer.write_event(Event::Start(BytesStart::new("color").with_attributes([
            ("priority", priority.to_string().as_str()),
            ("name", self.name.as_str()),
            ("c", rounded(cmyk.c.get(), 6).to_string().as_str()),
            ("m", rounded(cmyk.m.get(), 6).to_string().as_str()),
            ("y", rounded(cmyk.y.get(), 6).to_string().as_str()),
            ("k", rounded(cmyk.k.get(), 6).to_string().as_str()),
            ("opacity", self.opacity.get().to_string().as_str()),
        ])))?;
        let components: Vec<_> = self
            .components
            .iter()
            .filter_map(|component| {
                Some((
                    component.factor,
                    color_set.priority_of(component.color.into())?,
                ))
            })
            .collect();
        if self.knockout || !components.is_empty() {
            writer.write_event(Event::Start(
                BytesStart::new("spotcolors")
                    .with_attributes([("knockout", self.knockout.to_string().as_str())]),
            ))?;
            for (factor, priority) in components {
                writer.write_event(Event::Empty(BytesStart::new("component").with_attributes(
                    [
                        ("factor", rounded(factor.get(), 6).to_string().as_str()),
                        ("spotcolor", priority.to_string().as_str()),
                    ],
                )))?;
            }
            writer.write_event(Event::End(BytesEnd::new("spotcolors")))?;
        }
        let (cmyk, rgb) = self.values.sides();
        write_sides(writer, cmyk, rgb, self.rgb(color_set))?;
        writer.write_event(Event::End(BytesEnd::new("color")))?;
        Ok(())
    }
}

impl SymbolColor {
    /// Create a `SymbolColor` from a file color index.
    /// -1 or missing => `NoColor`, -900 => `RegistrationBlack`, >= 0 => Color lookup.
    pub(in crate::xml) fn from_index(index: i32, colors: &FileColors) -> Self {
        match index {
            -900 => Self::RegistrationBlack,
            _ => colors.get(index).map_or(Self::NoColor, Self::Color),
        }
    }

    /// The number that the file has for this color.
    pub(in crate::xml) fn to_index(self, colors: &ColorSet) -> i32 {
        match self {
            Self::Color(id) => colors.priority_of(id).map_or(-1, |place| place as i32),
            Self::RegistrationBlack => -900,
            Self::NoColor => -1,
        }
    }
}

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

/// Writes the `<cmyk>` and `<rgb>` elements, which say where each value comes
/// from. A value is `None` when converted from the other. The CMYK value is
/// on the `<color>` element instead, and `rgb_value` is the RGB value.
fn write_sides<W: std::io::Write>(
    writer: &mut Writer<W>,
    cmyk: Option<Source<Cmyk>>,
    rgb: Option<Source<Rgb>>,
    rgb_value: Rgb,
) -> Result<()> {
    let cmyk_method = match cmyk {
        None => "rgb",
        Some(Source::SpotColors) => "spotcolor",
        Some(Source::Given(_)) => "custom",
    };
    writer.write_event(Event::Empty(
        BytesStart::new("cmyk").with_attributes([("method", cmyk_method)]),
    ))?;

    let rgb_method = match rgb {
        None => "cmyk",
        Some(Source::SpotColors) => "spotcolor",
        Some(Source::Given(_)) => "custom",
    };
    writer.write_event(Event::Empty(BytesStart::new("rgb").with_attributes([
        ("method", rgb_method),
        ("r", rounded(rgb_value.r.get(), 6).to_string().as_str()),
        ("g", rounded(rgb_value.g.get(), 6).to_string().as_str()),
        ("b", rounded(rgb_value.b.get(), 6).to_string().as_str()),
    ])))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use quick_xml::{Reader, Writer, events::Event};

    use super::{Color, ColorComponent, MixedColor, SpotColor, SymbolColor};
    use crate::colors::ColorId;
    use crate::{
        colors::{Cmyk, ColorSet, MixedColorValues, Rgb, Source, SpotColorValues},
        utils::UnitF64,
    };

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    fn cmyk() -> TestResult<Cmyk> {
        Ok(Cmyk::new(0.1, 0.2, 0.3, 0.4)?)
    }

    fn rgb() -> TestResult<Rgb> {
        Ok(Rgb {
            r: 0.5.try_into()?,
            g: 0.25.try_into()?,
            b: 0.75.try_into()?,
        })
    }

    fn parse_set(colors: &str) -> TestResult<ColorSet> {
        let xml = format!(r#"<colors count="2">{colors}</colors>"#);
        let mut reader = Reader::from_str(&xml);
        reader.config_mut().expand_empty_elements = true;
        let Event::Start(start) = reader.read_event()? else {
            panic!("expected colors start");
        };
        Ok(ColorSet::parse(&mut reader, &start)?.0)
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

    #[test]
    fn colors_keep_their_opacity() -> TestResult {
        let spot = spot_xml("custom", "cmyk").replace("name=", r#"opacity="0.35" name="#);
        let mixed = mixed_xml("custom", "cmyk", true).replace("name=", r#"opacity="0.5" name="#);
        let set = parse_set(&format!("{spot}{mixed}"))?;
        let opacities = |set: &ColorSet| -> Vec<f64> {
            set.values().map(|color| color.opacity().get()).collect()
        };
        assert_eq!(opacities(&set), [0.35, 0.5]);

        let mut writer = Writer::new(Vec::new());
        set.write(&mut writer)?;
        let written = String::from_utf8(writer.into_inner())?;
        let (_, colors) = written.split_once('>').ok_or("no colors")?;
        assert_eq!(
            opacities(&parse_set(colors.trim_end_matches("</colors>"))?),
            [0.35, 0.5]
        );
        assert_eq!(opacities(&parse_set(&spot_xml("custom", "cmyk"))?), [1.]);
        Ok(())
    }

    #[test]
    fn symbols_refer_to_a_color_by_its_place_in_the_file_and_mixed_colors_by_priority() -> TestResult
    {
        let color = |priority: usize, name: &str, spotcolors: &str| {
            format!(
                r#"<color priority="{priority}" name="{name}" c="0" m="0" y="0" k="1" opacity="1"><spotcolors knockout="false">{spotcolors}</spotcolors><cmyk method="spotcolor"/><rgb method="spotcolor"/></color>"#
            )
        };
        let named = r#"<namedcolor screen_angle="0" screen_frequency="0">S</namedcolor>"#;
        let xml = format!(
            r#"<colors count="3">{}{}{}</colors>"#,
            color(5, "B", named),
            color(0, "A", named),
            color(7, "Mixed", r#"<component factor="1" spotcolor="5"/>"#),
        );
        let mut reader = Reader::from_str(&xml);
        reader.config_mut().expand_empty_elements = true;
        let Event::Start(start) = reader.read_event()? else {
            panic!("expected colors start");
        };
        let (set, file_colors) = ColorSet::parse(&mut reader, &start)?;
        let names: Vec<_> = set.values().map(Color::name).collect();
        assert_eq!(names, ["A", "B", "Mixed"], "ordered by priority");
        let id = |name| {
            set.iter()
                .find(|color| color.name() == name)
                .expect("read")
                .id()
        };
        let (a, b) = (id("A"), id("B"));

        for (index, color) in [(0, b), (1, a)] {
            assert_eq!(
                SymbolColor::from_index(index, &file_colors),
                SymbolColor::Color(color),
                "B is first in the file"
            );
        }
        assert_eq!(
            SymbolColor::from_index(5, &file_colors),
            SymbolColor::NoColor
        );
        let Some(Color::Mixed(mixed)) = set.values().nth(2) else {
            panic!("expected a mixed color");
        };
        let components: Vec<ColorId> = mixed.components.iter().map(|c| c.color.into()).collect();
        assert_eq!(components, [b]);
        Ok(())
    }

    fn spot_values(cmyk_method: &str, rgb_method: &str) -> TestResult<SpotColorValues> {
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
    ) -> TestResult<MixedColorValues> {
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
    fn spot_color_methods_parse_to_values() -> TestResult {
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
    fn mixed_color_methods_parse_to_values() -> TestResult {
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
    fn values_survive_a_write_and_parse() -> TestResult {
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
        let (parsed, _) = ColorSet::parse(&mut reader, &start)?;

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
