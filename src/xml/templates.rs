//! The `<templates>` section.

use std::path::PathBuf;

use geo_types::Coord;
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};

use crate::NonNegativeF64;
use crate::geo_referencing::GeoRef;
use crate::templates::{
    GdalTemplate, ImageTemplate, MapTemplate, Matrix3x3, OgrTemplate, PassPoint, Template,
    TemplateCommon, TemplateDefaults, TemplateEntry, TemplateTransform, TemplateTransformations,
    Templates, TrackTemplate, VectorGeoreferencing,
};
use crate::view::TemplateVisibility;
use crate::xml::reader::{XmlReader, attr, attr_or, coord, coord_or_zero};
use crate::xml::units::to_file_coords;
use crate::xml::{Error, Result};

impl TemplateDefaults {
    fn parse_attrs(element: &BytesStart<'_>) -> Self {
        let default = Self::default();
        let value = |name, default: NonNegativeF64| {
            NonNegativeF64::try_from(attr_or(element, name, default.get())).unwrap_or_default()
        };
        Self {
            use_meters_per_pixel: attr_or(element, "use_meters_per_pixel", false),
            meters_per_pixel: value("meters_per_pixel", default.meters_per_pixel),
            dpi: value("dpi", default.dpi),
            scale: attr_or(element, "scale", default.scale),
        }
    }

    fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        writer.write_event(Event::Empty(BytesStart::new("defaults").with_attributes([
            (
                "use_meters_per_pixel",
                self.use_meters_per_pixel.to_string().as_str(),
            ),
            (
                "meters_per_pixel",
                self.meters_per_pixel.get().to_string().as_str(),
            ),
            ("dpi", self.dpi.get().to_string().as_str()),
            ("scale", self.scale.to_string().as_str()),
        ])))?;
        Ok(())
    }
}

impl TemplateEntry {
    fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<TemplateVisibility> {
        self.template.write(writer)?;
        Ok(self.visibility)
    }
}

impl Templates {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
    ) -> Result<Self> {
        let mut entries = Vec::new();
        let mut defaults = TemplateDefaults::default();
        reader.children("templates", |reader, name, element| {
            match name {
                "template" => entries.push(TemplateEntry {
                    template: Template::parse(reader, element)?,
                    visibility: TemplateVisibility::default(),
                }),
                "defaults" => defaults = TemplateDefaults::parse_attrs(element),
                _ => (),
            }
            Ok(())
        })?;

        let first_in_front = attr(element, "first_front_template")?.unwrap_or(0);
        Ok(Self {
            in_front: entries.split_off(first_in_front.min(entries.len())),
            behind: entries,
            defaults,
        })
    }

    /// Writes the templates and returns their visibility in the order written.
    ///
    /// Closed templates are written last. Mapper has them in a list of their
    /// own, and counts only the open ones to find the first in front of the map
    /// and the one a visibility belongs to. So the file does not keep the place of
    /// a closed one among the others, nor on which side of the map it is.
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
    ) -> Result<Vec<TemplateVisibility>> {
        let is_open = |entry: &&TemplateEntry| entry.template.common().is_open;
        let count = self.behind.len() + self.in_front.len();
        let open_behind = self.behind.iter().filter(is_open).count();
        writer.write_event(Event::Start(BytesStart::new("templates").with_attributes(
            [
                ("count", count.to_string().as_str()),
                ("first_front_template", open_behind.to_string().as_str()),
            ],
        )))?;
        writer.get_mut().write_all(b"\n")?;
        let mut visibilities = Vec::with_capacity(count);
        let closed = self.iter().filter(|entry| !is_open(entry));
        for entry in self.iter().filter(is_open).chain(closed) {
            visibilities.push(entry.write(writer)?);
            writer.get_mut().write_all(b"\n")?;
        }
        self.defaults.write(writer)?;
        writer.get_mut().write_all(b"\n")?;
        writer.write_event(Event::End(BytesEnd::new("templates")))?;
        Ok(visibilities)
    }
}

impl VectorGeoreferencing {
    fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        write_spec(writer, "crs_spec", self.crs_spec.as_deref())?;
        write_spec(
            writer,
            "projected_crs_spec",
            self.projected_crs_spec.as_deref(),
        )?;
        if let Some(georeferencing) = &self.explicit {
            georeferencing.write(writer)?;
        }
        Ok(())
    }
}

fn write_spec<W: std::io::Write>(
    writer: &mut Writer<W>,
    name: &str,
    spec: Option<&str>,
) -> Result<()> {
    if let Some(spec) = spec {
        writer.write_event(Event::Start(BytesStart::new(name)))?;
        writer.write_event(Event::Text(BytesText::new(spec)))?;
        writer.write_event(Event::End(BytesEnd::new(name)))?;
    }
    Ok(())
}

impl Template {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
    ) -> Result<Self> {
        let mut transformations = None;
        let mut georeferencing = VectorGeoreferencing::default();
        reader.children("template", |reader, name, element| {
            match name {
                "transformations" => {
                    transformations = Some(TemplateTransformations::parse(reader, element)?);
                }
                // Older versions of this crate wrote the latter.
                "crs_spec" | "track_crs_spec" => georeferencing.crs_spec = Some(reader.text()?),
                "projected_crs_spec" => georeferencing.projected_crs_spec = Some(reader.text()?),
                "georeferencing" => {
                    georeferencing.explicit = Some(Box::new(GeoRef::parse(reader, element)?));
                }
                _ => (),
            }
            Ok(())
        })?;

        let common = TemplateCommon {
            is_open: attr_or(element, "open", false),
            name: attr_or(element, "name", String::new()),
            path: attr_or(element, "path", PathBuf::new()),
            relpath: attr_or(element, "relpath", PathBuf::new()),
            is_georeferenced: attr_or(element, "georef", false),
            group: attr(element, "group").ok().flatten(),
            transformations,
        };

        let template_type = attr_or(element, "type", String::new());
        let template = match template_type.as_str() {
            "TemplateTrack" => Self::Track(TrackTemplate {
                common,
                georeferencing,
            }),
            "TemplateMap" => Self::Map(MapTemplate { common }),
            "GdalTemplate" => Self::Gdal(GdalTemplate {
                common,
                crs_spec: georeferencing.crs_spec,
            }),
            "OgrTemplate" => Self::Ogr(OgrTemplate {
                common,
                georeferencing,
            }),
            "TemplateImage" => Self::Image(ImageTemplate {
                common,
                crs_spec: georeferencing.crs_spec,
            }),
            _ => return Err(Error::UnknownTemplateType(template_type)),
        };
        Ok(template)
    }

    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        let common = self.common();

        let mut start = BytesStart::new("template").with_attributes([
            ("type", self.type_name()),
            ("open", common.is_open.to_string().as_str()),
            ("name", common.name.as_str()),
            ("path", common.path.to_string_lossy().as_ref()),
            ("relpath", common.relpath.to_string_lossy().as_ref()),
        ]);

        if common.is_georeferenced {
            start.push_attribute(("georef", "true"));
        }
        if let Some(group) = common.group {
            start.push_attribute(("group", group.to_string().as_str()));
        }

        writer.write_event(Event::Start(start))?;

        if let Some(t) = &common.transformations {
            t.write(writer)?;
        }

        match &self {
            Self::Image(t) => write_spec(writer, "crs_spec", t.crs_spec.as_deref())?,
            Self::Gdal(t) => write_spec(writer, "crs_spec", t.crs_spec.as_deref())?,
            Self::Track(t) => t.georeferencing.write(writer)?,
            Self::Ogr(t) => t.georeferencing.write(writer)?,
            Self::Map(_) => {}
        }

        writer.write_event(Event::End(BytesEnd::new("template")))?;
        Ok(())
    }
}

impl TemplateTransformations {
    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        let mut start = BytesStart::new("transformations");
        if self.is_adjusted {
            start.push_attribute(("adjusted", "true"));
        }
        if self.is_adjustment_dirty {
            start.push_attribute(("adjustment_dirty", "true"));
        }
        start.push_attribute(("passpoints", self.passpoints.len().to_string().as_str()));

        writer.write_event(Event::Start(start))?;

        self.active_transform.write(writer, "active")?;
        self.other_transform.write(writer, "other")?;

        for pp in &self.passpoints {
            pp.write(writer)?;
        }

        for (matrix, role) in [
            (&self.map_to_template, "map_to_template"),
            (&self.template_to_map, "template_to_map"),
            (&self.template_to_map_other, "template_to_map_other"),
        ] {
            Matrix3x3::write(matrix.as_ref(), writer, role)?;
        }

        writer.write_event(Event::End(BytesEnd::new("transformations")))?;
        Ok(())
    }
}

impl TemplateTransformations {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
    ) -> Result<Self> {
        let is_adjusted = attr_or(element, "adjusted", false);
        let is_adjustment_dirty = attr_or(element, "adjustment_dirty", false);

        let mut active_transform = TemplateTransform::default();
        let mut other_transform = None;
        let mut passpoints = Vec::new();
        let mut map_to_template = None;
        let mut template_to_map = None;
        let mut template_to_map_other = None;
        reader.children("transformations", |reader, name, element| {
            let role = attr_or(element, "role", String::new());
            match (name, role.as_str()) {
                ("transformation", "") => (),
                ("transformation", "other") => {
                    other_transform = Some(TemplateTransform::parse(element));
                }
                ("transformation", _) => active_transform = TemplateTransform::parse(element),
                ("passpoint", _) => passpoints.push(PassPoint::parse(reader, element)?),
                ("matrix", "map_to_template") => map_to_template = Matrix3x3::parse(reader)?,
                ("matrix", "template_to_map") => template_to_map = Matrix3x3::parse(reader)?,
                ("matrix", "template_to_map_other") => {
                    template_to_map_other = Matrix3x3::parse(reader)?;
                }
                _ => (),
            }
            Ok(())
        })?;

        Ok(Self {
            is_adjusted,
            is_adjustment_dirty,
            other_transform: other_transform.unwrap_or_else(|| active_transform.clone()),
            active_transform,
            passpoints,
            map_to_template,
            template_to_map,
            template_to_map_other,
        })
    }
}

impl TemplateTransform {
    fn parse(element: &BytesStart<'_>) -> Self {
        Self {
            template_pos: coord_or_zero(element, "x", "y"),
            template_rotation: attr_or(element, "rotation", 0.),
            template_scale: Coord {
                x: attr_or(element, "scale_x", 1.),
                y: attr_or(element, "scale_y", 1.),
            },
            template_shear: attr_or(element, "shear", 0.),
        }
    }

    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        role: &str,
    ) -> Result<()> {
        let pos = to_file_coords(self.template_pos)?;
        let mut start = BytesStart::new("transformation").with_attributes([
            ("role", role),
            ("x", pos.x.to_string().as_str()),
            ("y", pos.y.to_string().as_str()),
            ("scale_x", self.template_scale.x.to_string().as_str()),
            ("scale_y", self.template_scale.y.to_string().as_str()),
            ("rotation", self.template_rotation.to_string().as_str()),
        ]);
        if self.template_shear != 0.0 {
            start.push_attribute(("shear", self.template_shear.to_string().as_str()));
        }
        writer.write_event(Event::Empty(start))?;
        Ok(())
    }
}

impl PassPoint {
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
    ) -> Result<Self> {
        let mut src = None;
        let mut dest = None;
        let mut calc = None;
        reader.children("passpoint", |reader, name, _| {
            match name {
                "source" => src = Some(parse_inner_coord(reader, "source")?),
                "destination" => dest = Some(parse_inner_coord(reader, "destination")?),
                "calculated" => calc = Some(parse_inner_coord(reader, "calculated")?),
                _ => (),
            }
            Ok(())
        })?;

        let calculated_coord = calc.ok_or(Error::MissingElement("calculated"))?;
        // Mapper writes a negative error for a point it has not calculated, or
        // that was dragged since.
        let error: Option<f64> = attr(element, "error").ok().flatten();
        Ok(Self {
            src_coord: src.ok_or(Error::MissingElement("source"))?,
            dest_coord: dest.ok_or(Error::MissingElement("destination"))?,
            calculated_coord,
            is_calculated: error
                .map_or_else(|| calculated_coord != Coord::zero(), |error| error >= 0.),
        })
    }

    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        writer.write_event(Event::Start(BytesStart::new("passpoint").with_attributes(
            [("error", self.error().unwrap_or(-1.).to_string().as_str())],
        )))?;
        write_coord_wrapper(writer, "source", &self.src_coord)?;
        write_coord_wrapper(writer, "destination", &self.dest_coord)?;
        write_coord_wrapper(writer, "calculated", &self.calculated_coord)?;

        writer.write_event(Event::End(BytesEnd::new("passpoint")))?;
        Ok(())
    }
}

impl Matrix3x3 {
    /// Reads a `<matrix>`. A template that has not been placed has empty ones.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
    ) -> Result<Option<Self>> {
        let mut values = Vec::new();
        reader.children("matrix", |_, name, element| {
            if name == "element" {
                values.push(attr(element, "value")?.unwrap_or(0.));
            }
            Ok(())
        })?;

        if values.is_empty() {
            return Ok(None);
        }
        let values = values.try_into().map_err(|_not_nine: Vec<f64>| {
            Error::Malformed("a <matrix> does not have nine elements".to_owned())
        })?;
        Ok(Some(Self(values)))
    }

    /// Writes a `<matrix>`, which is empty if there is none.
    pub(in crate::xml) fn write<W: std::io::Write>(
        matrix: Option<&Self>,
        writer: &mut Writer<W>,
        role: &str,
    ) -> Result<()> {
        let size = if matrix.is_some() { "3" } else { "0" };
        writer.write_event(Event::Start(BytesStart::new("matrix").with_attributes([
            ("role", role),
            ("n", size),
            ("m", size),
        ])))?;
        for val in matrix.into_iter().flat_map(|matrix| matrix.0) {
            writer.write_event(Event::Empty(
                BytesStart::new("element").with_attributes([("value", val.to_string().as_str())]),
            ))?;
        }
        writer.write_event(Event::End(BytesEnd::new("matrix")))?;
        Ok(())
    }
}

fn write_coord_wrapper<W: std::io::Write>(
    writer: &mut Writer<W>,
    wrapper_name: &str,
    coord: &Coord,
) -> Result<()> {
    let coord = to_file_coords(*coord)?;
    writer.write_event(Event::Start(BytesStart::new(wrapper_name)))?;
    writer.write_event(Event::Empty(BytesStart::new("coord").with_attributes([
        ("x", format!("{}", coord.x).as_str()),
        ("y", format!("{}", coord.y).as_str()),
    ])))?;
    writer.write_event(Event::End(BytesEnd::new(wrapper_name)))?;
    Ok(())
}

/// Reads the `<coord>` in an element that has only that.
fn parse_inner_coord<R: std::io::BufRead>(
    reader: &mut XmlReader<R>,
    parent: &'static str,
) -> Result<Coord> {
    let mut position = Coord::zero();
    reader.children(parent, |_, name, element| {
        if name == "coord" {
            position = coord(element, "x", "y")?;
        }
        Ok(())
    })?;
    Ok(position)
}
