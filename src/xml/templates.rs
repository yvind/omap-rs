//! The `<templates>` section.

use std::path::PathBuf;

use geo_types::Coord;
use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::NonNegativeF64;
use crate::geo_referencing::GeoRef;
use crate::templates::{
    Matrix3x3, PassPoint, Template, TemplateCommon, TemplateDefaults, TemplateEntry, TemplateKind,
    TemplateTransform, TemplateTransformations, Templates, VectorGeoreferencing,
};
use crate::view::TemplateVisibility;
use crate::xml::reader::{XmlReader, attr, attr_or, coord, coord_or_zero};
use crate::xml::tag::{Tag, new_line};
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
        Tag::new("defaults")
            .attr("use_meters_per_pixel", self.use_meters_per_pixel)
            .attr("meters_per_pixel", self.meters_per_pixel.get())
            .attr("dpi", self.dpi.get())
            .attr("scale", self.scale)
            .empty(writer)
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
        let is_open = |entry: &&TemplateEntry| entry.template.common.is_open;
        let open_behind = self.behind.iter().filter(is_open).count();
        let closed = self.iter().filter(|entry| !is_open(entry));
        let entries: Vec<_> = self.iter().filter(is_open).chain(closed).collect();
        Tag::new("templates")
            .attr("count", entries.len())
            .attr("first_front_template", open_behind)
            .content(writer, |writer| {
                new_line(writer)?;
                for entry in &entries {
                    entry.template.write(writer)?;
                    new_line(writer)?;
                }
                self.defaults.write(writer)?;
                new_line(writer)
            })?;
        Ok(entries.iter().map(|entry| entry.visibility).collect())
    }
}

impl VectorGeoreferencing {
    fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        write_crs_spec(writer, self.crs_spec.as_deref())?;
        if let Some(spec) = &self.projected_crs_spec {
            Tag::new("projected_crs_spec").text(writer, spec)?;
        }
        if let Some(georeferencing) = &self.explicit {
            georeferencing.write(writer)?;
        }
        Ok(())
    }
}

fn write_crs_spec<W: std::io::Write>(writer: &mut Writer<W>, spec: Option<&str>) -> Result<()> {
    spec.map_or(Ok(()), |spec| Tag::new("crs_spec").text(writer, spec))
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
        let kind = match template_type.as_str() {
            "TemplateImage" => TemplateKind::Image {
                crs_spec: georeferencing.crs_spec,
            },
            "TemplateMap" => TemplateKind::Map,
            "TemplateTrack" => TemplateKind::Track(georeferencing),
            "GdalTemplate" => TemplateKind::Gdal {
                crs_spec: georeferencing.crs_spec,
            },
            "OgrTemplate" => TemplateKind::Ogr(georeferencing),
            _ => return Err(Error::UnknownTemplateType(template_type)),
        };
        Ok(Self { common, kind })
    }

    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        let common = &self.common;
        let template_type = match self.kind {
            TemplateKind::Image { .. } => "TemplateImage",
            TemplateKind::Map => "TemplateMap",
            TemplateKind::Track(_) => "TemplateTrack",
            TemplateKind::Gdal { .. } => "GdalTemplate",
            TemplateKind::Ogr(_) => "OgrTemplate",
        };
        Tag::new("template")
            .attr("type", template_type)
            .attr("open", common.is_open)
            .attr("name", &common.name)
            .attr("path", common.path.to_string_lossy())
            .attr("relpath", common.relpath.to_string_lossy())
            .flag("georef", common.is_georeferenced)
            .optional("group", common.group)
            .content(writer, |writer| {
                if let Some(transformations) = &common.transformations {
                    transformations.write(writer)?;
                }
                match &self.kind {
                    TemplateKind::Image { crs_spec } | TemplateKind::Gdal { crs_spec } => {
                        write_crs_spec(writer, crs_spec.as_deref())
                    }
                    TemplateKind::Track(georeferencing) | TemplateKind::Ogr(georeferencing) => {
                        georeferencing.write(writer)
                    }
                    TemplateKind::Map => Ok(()),
                }
            })
    }
}

impl TemplateTransformations {
    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        Tag::new("transformations")
            .flag("adjusted", self.is_adjusted)
            .flag("adjustment_dirty", self.is_adjustment_dirty)
            .attr("passpoints", self.passpoints.len())
            .content(writer, |writer| {
                self.active_transform.write(writer, "active")?;
                self.other_transform.write(writer, "other")?;
                for passpoint in &self.passpoints {
                    passpoint.write(writer)?;
                }
                for (matrix, role) in [
                    (&self.map_to_template, "map_to_template"),
                    (&self.template_to_map, "template_to_map"),
                    (&self.template_to_map_other, "template_to_map_other"),
                ] {
                    Matrix3x3::write(matrix.as_ref(), writer, role)?;
                }
                Ok(())
            })
    }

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
        Tag::new("transformation")
            .attr("role", role)
            .attr("x", pos.x)
            .attr("y", pos.y)
            .attr("scale_x", self.template_scale.x)
            .attr("scale_y", self.template_scale.y)
            .attr("rotation", self.template_rotation)
            .nonzero("shear", self.template_shear)
            .empty(writer)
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
        Tag::new("passpoint")
            .attr("error", self.error().unwrap_or(-1.))
            .content(writer, |writer| {
                for (name, position) in [
                    ("source", self.src_coord),
                    ("destination", self.dest_coord),
                    ("calculated", self.calculated_coord),
                ] {
                    let position = to_file_coords(position)?;
                    let coord = Tag::new("coord")
                        .attr("x", position.x)
                        .attr("y", position.y);
                    Tag::new(name).content(writer, |writer| coord.empty(writer))?;
                }
                Ok(())
            })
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
        let size = if matrix.is_some() { 3 } else { 0 };
        Tag::new("matrix")
            .attr("role", role)
            .attr("n", size)
            .attr("m", size)
            .content(writer, |writer| {
                for value in matrix.into_iter().flat_map(|matrix| matrix.0) {
                    Tag::new("element").attr("value", value).empty(writer)?;
                }
                Ok(())
            })
    }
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
