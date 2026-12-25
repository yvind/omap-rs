//! The `<view>` section.

use std::str::FromStr;

use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, Event};

use crate::NonNegativeF64;
use crate::templates::Templates;
use crate::utils::UnitF64;
use crate::view::{Grid, GridAlignment, GridDisplay, GridUnit, TemplateVisibility, View};
use crate::xml::reader::{XmlReader, attr_or, coord_or_zero};
use crate::xml::units::to_file_coords;
use crate::xml::{Error, Result};

impl TemplateVisibility {
    fn parse_attrs(element: &BytesStart<'_>) -> Self {
        Self {
            opacity: UnitF64::clamped_from(attr_or(element, "opacity", 1.)),
            visible: attr_or(element, "visible", false),
        }
    }
}

impl FromStr for GridDisplay {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "0" => Ok(Self::Hidden),
            "1" => Ok(Self::AllLines),
            "2" => Ok(Self::HorizontalLines),
            "3" => Ok(Self::VerticalLines),
            _ => Err(Error::ViewError),
        }
    }
}

impl From<u8> for GridDisplay {
    fn from(value: u8) -> Self {
        match value {
            1 => Self::AllLines,
            2 => Self::HorizontalLines,
            3 => Self::VerticalLines,
            _ => Self::Hidden,
        }
    }
}

impl AsRef<str> for GridDisplay {
    fn as_ref(&self) -> &str {
        match self {
            Self::Hidden => "0",
            Self::AllLines => "1",
            Self::HorizontalLines => "2",
            Self::VerticalLines => "3",
        }
    }
}

impl FromStr for GridAlignment {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "0" => Ok(Self::MagneticNorth),
            "1" => Ok(Self::GridNorth),
            "2" => Ok(Self::TrueNorth),
            _ => Err(Error::ViewError),
        }
    }
}

impl From<u8> for GridAlignment {
    fn from(value: u8) -> Self {
        match value {
            1 => Self::GridNorth,
            2 => Self::TrueNorth,
            _ => Self::MagneticNorth,
        }
    }
}

impl AsRef<str> for GridAlignment {
    fn as_ref(&self) -> &str {
        match self {
            Self::MagneticNorth => "0",
            Self::GridNorth => "1",
            Self::TrueNorth => "2",
        }
    }
}

impl FromStr for GridUnit {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "0" => Ok(Self::MetersOnGround),
            "1" => Ok(Self::MillimetresOnMap),
            "2" => Ok(Self::PixelsOnScreen),
            _ => Err(Error::ViewError),
        }
    }
}

impl From<u8> for GridUnit {
    fn from(value: u8) -> Self {
        match value {
            1 => Self::MillimetresOnMap,
            2 => Self::PixelsOnScreen,
            _ => Self::MetersOnGround,
        }
    }
}

impl AsRef<str> for GridUnit {
    fn as_ref(&self) -> &str {
        match self {
            Self::MetersOnGround => "0",
            Self::MillimetresOnMap => "1",
            Self::PixelsOnScreen => "2",
        }
    }
}

impl Grid {
    fn parse_attrs(element: &BytesStart<'_>) -> Self {
        let default = Self::default();
        Self {
            color: attr_or(element, "color", default.color),
            display: attr_or(element, "display", default.display),
            alignment: attr_or(element, "alignment", default.alignment),
            additional_rotation: attr_or(element, "additional_rotation", 0.),
            unit: attr_or(element, "unit", default.unit),
            h_spacing: attr_or(element, "h_spacing", default.h_spacing),
            v_spacing: attr_or(element, "v_spacing", default.v_spacing),
            h_offset: attr_or(element, "h_offset", 0.),
            v_offset: attr_or(element, "v_offset", 0.),
            snapping_enabled: attr_or(element, "snapping_enabled", false),
        }
    }

    fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        writer.write_event(Event::Empty(BytesStart::new("grid").with_attributes([
            ("color", self.color.to_string().as_str()),
            ("display", self.display.as_ref()),
            ("alignment", self.alignment.as_ref()),
            (
                "additional_rotation",
                self.additional_rotation.to_string().as_str(),
            ),
            ("unit", self.unit.as_ref()),
            ("h_spacing", self.h_spacing.to_string().as_str()),
            ("v_spacing", self.v_spacing.to_string().as_str()),
            ("h_offset", self.h_offset.to_string().as_str()),
            ("v_offset", self.v_offset.to_string().as_str()),
            (
                "snapping_enabled",
                self.snapping_enabled.to_string().as_str(),
            ),
        ])))?;
        Ok(())
    }
}

impl View {
    /// Reads the view, and the visibility of each of the `templates`.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
        templates: &mut Templates,
    ) -> Result<Self> {
        let mut view = Self {
            area_hatching_enabled: attr_or(element, "area_hatching_enabled", false),
            baseline_view_enabled: attr_or(element, "baseline_view_enabled", false),
            ..Self::default()
        };
        reader.children("view", |_, name, element| {
            match name {
                "grid" => view.grid = Grid::parse_attrs(element),
                "map_view" => {
                    view.grid_visible = attr_or(element, "grid", false);
                    view.overprinting_simulation_enabled =
                        attr_or(element, "overprinting_simulation_enabled", false);
                    view.zoom = NonNegativeF64::clamped_from(attr_or(element, "zoom", 1.));
                    view.rotation = attr_or(element, "rotation", 0.);
                    view.view_centre = coord_or_zero(element, "position_x", "position_y");
                }
                "map" => view.map_visibility = TemplateVisibility::parse_attrs(element),
                "templates" => view.all_templates_hidden = attr_or(element, "hidden", false),
                "ref" => {
                    if let Some(entry) =
                        templates
                            .iter_mut()
                            .nth(attr_or(element, "template", usize::MAX))
                    {
                        entry.visibility = TemplateVisibility::parse_attrs(element);
                    }
                }
                _ => (),
            }
            Ok(())
        })?;
        Ok(view)
    }

    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        visibilities: Vec<TemplateVisibility>,
    ) -> Result<()> {
        let mut bs = BytesStart::new("view");
        if self.area_hatching_enabled {
            bs.push_attribute(("area_hatching_enabled", "true"));
        }
        if self.baseline_view_enabled {
            bs.push_attribute(("baseline_view_enabled", "true"));
        }
        writer.write_event(Event::Start(bs))?;

        self.grid.write(writer)?;

        let position = to_file_coords(self.view_centre)?;
        let (position_x, position_y) = (position.x, position.y);
        let mut mv = BytesStart::new("map_view").with_attributes([
            ("zoom", self.zoom.get().to_string().as_str()),
            ("position_x", position_x.to_string().as_str()),
            ("position_y", position_y.to_string().as_str()),
        ]);

        if self.rotation != 0.0 {
            mv.push_attribute(("rotation", self.rotation.to_string().as_str()));
        }

        if self.grid_visible {
            mv.push_attribute(("grid", "true"));
        }
        if self.overprinting_simulation_enabled {
            mv.push_attribute(("overprinting_simulation_enabled", "true"));
        }

        writer.write_event(Event::Start(mv))?;

        writer.write_event(Event::Empty(BytesStart::new("map").with_attributes([
            (
                "opacity",
                self.map_visibility.opacity.get().to_string().as_str(),
            ),
            ("visible", self.map_visibility.visible.to_string().as_str()),
        ])))?;

        let mut element = BytesStart::new("templates")
            .with_attributes([("count", visibilities.len().to_string().as_str())]);
        if self.all_templates_hidden {
            element.push_attribute(("hidden", "true"));
        }
        writer.write_event(Event::Start(element))?;
        for (index, vis) in visibilities.into_iter().enumerate() {
            writer.write_event(Event::Empty(BytesStart::new("ref").with_attributes([
                ("template", index.to_string().as_str()),
                ("opacity", vis.opacity.get().to_string().as_str()),
                ("visible", vis.visible.to_string().as_str()),
            ])))?;
        }
        writer.write_event(Event::End(BytesEnd::new("templates")))?;

        writer.write_event(Event::End(BytesEnd::new("map_view")))?;

        writer.write_event(Event::End(BytesEnd::new("view")))?;

        Ok(())
    }
}
