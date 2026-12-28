//! The `<view>` section.

use std::str::FromStr;

use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::NonNegativeF64;
use crate::templates::Templates;
use crate::utils::UnitF64;
use crate::view::{Grid, GridAlignment, GridDisplay, GridUnit, TemplateVisibility, View};
use crate::xml::reader::{XmlReader, attr_or, coord_or_zero};
use crate::xml::tag::Tag;
use crate::xml::units::to_file_coords;
use crate::xml::{Error, Result};

impl TemplateVisibility {
    fn parse_attrs(element: &BytesStart<'_>) -> Self {
        Self {
            opacity: UnitF64::clamped_from(attr_or(element, "opacity", 1.)),
            visible: attr_or(element, "visible", false),
        }
    }

    fn write<W: std::io::Write>(self, tag: Tag, writer: &mut Writer<W>) -> Result<()> {
        tag.attr("opacity", self.opacity.get())
            .attr("visible", self.visible)
            .empty(writer)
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
            _ => Err(Error::Malformed(format!("unknown grid display {s:?}"))),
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
            _ => Err(Error::Malformed(format!("unknown grid alignment {s:?}"))),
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
            _ => Err(Error::Malformed(format!("unknown grid unit {s:?}"))),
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
        Tag::new("grid")
            .attr("color", self.color)
            .attr("display", self.display.as_ref())
            .attr("alignment", self.alignment.as_ref())
            .attr("additional_rotation", self.additional_rotation)
            .attr("unit", self.unit.as_ref())
            .attr("h_spacing", self.h_spacing)
            .attr("v_spacing", self.v_spacing)
            .attr("h_offset", self.h_offset)
            .attr("v_offset", self.v_offset)
            .attr("snapping_enabled", self.snapping_enabled)
            .empty(writer)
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
        reader.children("view", |reader, name, element| {
            match name {
                "grid" => view.grid = Grid::parse_attrs(element),
                "map_view" => {
                    view.grid_visible = attr_or(element, "grid", false);
                    view.overprinting_simulation_enabled =
                        attr_or(element, "overprinting_simulation_enabled", false);
                    view.zoom = NonNegativeF64::clamped_from(attr_or(element, "zoom", 1.));
                    view.rotation = attr_or(element, "rotation", 0.);
                    view.view_centre = coord_or_zero(element, "position_x", "position_y");
                    view.parse_visibility(reader, templates)?;
                }
                _ => (),
            }
            Ok(())
        })?;
        Ok(view)
    }

    /// Reads what is visible of the map and of the `templates`, in a `<map_view>`.
    fn parse_visibility<R: std::io::BufRead>(
        &mut self,
        reader: &mut XmlReader<R>,
        templates: &mut Templates,
    ) -> Result<()> {
        reader.children("map_view", |reader, name, element| {
            match name {
                "map" => self.map_visibility = TemplateVisibility::parse_attrs(element),
                "templates" => {
                    self.all_templates_hidden = attr_or(element, "hidden", false);
                    reader.children("templates", |_, name, element| {
                        let index = attr_or(element, "template", usize::MAX);
                        if name == "ref"
                            && let Some(entry) = templates.iter_mut().nth(index)
                        {
                            entry.visibility = TemplateVisibility::parse_attrs(element);
                        }
                        Ok(())
                    })?;
                }
                _ => (),
            }
            Ok(())
        })
    }

    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        visibilities: Vec<TemplateVisibility>,
    ) -> Result<()> {
        let position = to_file_coords(self.view_centre)?;
        let map_view = Tag::new("map_view")
            .attr("zoom", self.zoom.get())
            .attr("position_x", position.x)
            .attr("position_y", position.y)
            .nonzero("rotation", self.rotation)
            .flag("grid", self.grid_visible)
            .flag(
                "overprinting_simulation_enabled",
                self.overprinting_simulation_enabled,
            );
        let templates = Tag::new("templates")
            .attr("count", visibilities.len())
            .flag("hidden", self.all_templates_hidden);

        Tag::new("view")
            .flag("area_hatching_enabled", self.area_hatching_enabled)
            .flag("baseline_view_enabled", self.baseline_view_enabled)
            .content(writer, |writer| {
                self.grid.write(writer)?;
                map_view.content(writer, |writer| {
                    self.map_visibility.write(Tag::new("map"), writer)?;
                    templates.content(writer, |writer| {
                        for (index, visibility) in visibilities.iter().enumerate() {
                            visibility.write(Tag::new("ref").attr("template", index), writer)?;
                        }
                        Ok(())
                    })
                })
            })
    }
}
