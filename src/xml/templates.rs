//! The `<templates>` section.

use std::path::PathBuf;

use geo_types::Coord;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};

use crate::geo_referencing::GeoRef;
use crate::templates::{
    GdalTemplate, ImageTemplate, MapTemplate, Matrix3x3, OgrTemplate, PassPoint, Template,
    TemplateCommon, TemplateDefaults, TemplateEntry, TemplateTransform, TemplateTransformations,
    Templates, TrackTemplate, VectorGeoreferencing,
};
use crate::view::TemplateVisibility;
use crate::xml::attrs::{parse_attr, parse_attr_raw, try_get_attr_raw};
use crate::xml::read_text;
use crate::xml::units::{from_file_coords, to_file_coords};
use crate::xml::{Error, Result, Section};

impl TemplateDefaults {
    fn parse_attrs(bs: &BytesStart<'_>) -> Self {
        let mut d = Self {
            use_meters_per_pixel: false,
            ..Self::default()
        };
        for attr in bs.attributes().filter_map(Result::ok) {
            match attr.key.local_name().as_ref() {
                "use_meters_per_pixel" => {
                    d.use_meters_per_pixel = attr.as_bool().unwrap_or(d.use_meters_per_pixel);
                }
                "meters_per_pixel" => {
                    d.meters_per_pixel = parse_attr_raw(attr.value)
                        .unwrap_or_else(|_| d.meters_per_pixel.get())
                        .try_into()
                        .unwrap_or_default();
                }
                "dpi" => {
                    d.dpi = parse_attr_raw(attr.value)
                        .unwrap_or_else(|_| d.dpi.get())
                        .try_into()
                        .unwrap_or_default();
                }
                "scale" => d.scale = parse_attr_raw(attr.value).unwrap_or(d.scale),
                _ => {}
            }
        }
        d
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
        reader: &mut Reader<R>,
        event: &BytesStart<'_>,
    ) -> Result<Self> {
        let first_in_front: usize = try_get_attr_raw(event, "first_front_template")?.unwrap_or(0);

        let mut templates = Vec::new();
        let mut defaults = TemplateDefaults::default();

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(bs) => match bs.local_name().as_ref() {
                    "template" => {
                        templates.push(TemplateEntry {
                            template: Template::parse(reader, &bs)?,
                            visibility: TemplateVisibility::default(),
                        });
                    }
                    "defaults" => {
                        defaults = TemplateDefaults::parse_attrs(&bs);
                    }
                    _ => {}
                },
                Event::End(be) if be.local_name().as_ref() == "templates" => break,
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::Templates));
                }
                _ => {}
            }
        }

        let in_front = templates.split_off(first_in_front.min(templates.len()));
        Ok(Self {
            behind: templates,
            in_front,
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
        reader: &mut Reader<R>,
        bs: &BytesStart<'_>,
    ) -> Result<Self> {
        let mut template_type = String::new();
        let mut is_open = false;
        let mut name = String::new();
        let mut path = PathBuf::new();
        let mut relpath = PathBuf::new();
        let mut is_georeferenced = false;
        let mut group = None;

        for attr in bs.attributes().filter_map(Result::ok) {
            match attr.key.local_name().as_ref() {
                "type" => template_type = parse_attr_raw(attr.value).unwrap_or(template_type),
                "open" => is_open = attr.as_bool().unwrap_or(false),
                "name" => name = parse_attr(attr).unwrap_or(name),
                "path" => path = parse_attr(attr).unwrap_or(path),
                "relpath" => relpath = parse_attr(attr).unwrap_or(relpath),
                "georef" => is_georeferenced = attr.as_bool().unwrap_or(false),
                // Mapper can have -1 for no group.
                "group" => group = parse_attr_raw(attr.value).ok(),
                _ => {}
            }
        }

        let mut transformations = None;
        let mut georeferencing = VectorGeoreferencing::default();

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(child) => match child.local_name().as_ref() {
                    "transformations" => {
                        transformations = Some(TemplateTransformations::parse(reader, &child)?);
                    }
                    // Older versions of this crate wrote the latter.
                    "crs_spec" | "track_crs_spec" => {
                        georeferencing.crs_spec = Some(read_text(reader)?);
                    }
                    "projected_crs_spec" => {
                        georeferencing.projected_crs_spec = Some(read_text(reader)?);
                    }
                    "georeferencing" => {
                        georeferencing.explicit = Some(Box::new(GeoRef::parse(reader, &child)?));
                    }
                    _ => {}
                },
                Event::End(be) if be.local_name().as_ref() == "template" => break,
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::Template));
                }
                _ => {}
            }
        }

        let common = TemplateCommon {
            is_open,
            name,
            path,
            relpath,
            is_georeferenced,
            group,
            transformations,
        };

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
        reader: &mut Reader<R>,
        bs: &BytesStart<'_>,
    ) -> Result<Self> {
        let flag = |name| try_get_attr_raw(bs, name).ok().flatten().unwrap_or(false);
        let is_adjusted = flag("adjusted");
        let is_adjustment_dirty = flag("adjustment_dirty");

        let mut active_transform = TemplateTransform::default();
        let mut other_transform = None;
        let mut passpoints = Vec::new();
        let mut map_to_template = None;
        let mut template_to_map = None;
        let mut template_to_map_other = None;

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(child) => match child.local_name().as_ref() {
                    "transformation" => {
                        let t = TemplateTransform::parse(&child);
                        if let Some(role) = child
                            .attributes()
                            .filter_map(Result::ok)
                            .find(|a| a.key.local_name().as_ref() == "role")
                        {
                            match role.value.as_ref() {
                                "other" => other_transform = Some(t),
                                _ => active_transform = t,
                            }
                        }
                    }
                    "passpoint" => {
                        passpoints.push(PassPoint::parse(reader, &child)?);
                    }
                    "matrix" => {
                        let m = Matrix3x3::parse(reader)?;
                        if let Some(role) = child
                            .attributes()
                            .filter_map(Result::ok)
                            .find(|a| a.key.local_name().as_ref() == "role")
                        {
                            match role.value.as_ref() {
                                "map_to_template" => map_to_template = m,
                                "template_to_map" => template_to_map = m,
                                "template_to_map_other" => template_to_map_other = m,
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                },
                Event::End(be) if be.local_name().as_ref() == "transformations" => {
                    break;
                }
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::TemplateTransformations));
                }
                _ => {}
            }
        }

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
    pub(in crate::xml) fn parse(bs: &BytesStart<'_>) -> Self {
        let mut t = Self::default();
        let mut pos = Coord::default();
        for attr in bs.attributes().filter_map(Result::ok) {
            match attr.key.local_name().as_ref() {
                "x" => pos.x = parse_attr_raw::<i32>(attr.value).unwrap_or(0),
                "y" => pos.y = parse_attr_raw::<i32>(attr.value).unwrap_or(0),
                "rotation" => t.template_rotation = parse_attr_raw(attr.value).unwrap_or(0.),
                "scale_x" => t.template_scale.x = parse_attr_raw(attr.value).unwrap_or(1.),
                "scale_y" => t.template_scale.y = parse_attr_raw(attr.value).unwrap_or(1.),
                "shear" => t.template_shear = parse_attr_raw(attr.value).unwrap_or(0.),
                _ => {}
            }
        }
        t.template_pos = from_file_coords(pos);
        t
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
        reader: &mut Reader<R>,
        start: &BytesStart<'_>,
    ) -> Result<Self> {
        // Mapper writes a negative error for a point it has not calculated, or
        // that was dragged since.
        let error: Option<f64> = try_get_attr_raw(start, "error").ok().flatten();
        let mut src = None;
        let mut dest = None;
        let mut calc = None;

        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(child) => match child.local_name().as_ref() {
                    "source" => src = parse_inner_coord(reader, "source").ok(),
                    "destination" => dest = parse_inner_coord(reader, "destination").ok(),
                    "calculated" => calc = parse_inner_coord(reader, "calculated").ok(),
                    _ => {}
                },
                Event::End(be) if be.local_name().as_ref() == "passpoint" => {
                    break;
                }
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::PassPoint));
                }
                _ => {}
            }
        }

        if let Some(src_coord) = src
            && let Some(dest_coord) = dest
            && let Some(calculated_coord) = calc
        {
            let is_calculated =
                error.map_or_else(|| calculated_coord != Coord::zero(), |e| e >= 0.);
            Ok(Self {
                src_coord,
                dest_coord,
                calculated_coord,
                is_calculated,
            })
        } else {
            Err(Error::TemplateError)
        }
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
        reader: &mut Reader<R>,
    ) -> Result<Option<Self>> {
        let mut values = Vec::new();
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(child) if child.local_name().as_ref() == "element" => {
                    values.push(try_get_attr_raw(&child, "value")?.unwrap_or(0.));
                }
                Event::End(be) if be.local_name().as_ref() == "matrix" => break,
                Event::Eof => {
                    return Err(Error::UnexpectedEof(Section::Matrix));
                }
                _ => {}
            }
        }

        if values.is_empty() {
            return Ok(None);
        }
        let values = values
            .try_into()
            .map_err(|_not_nine: Vec<f64>| Error::TemplateError)?;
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

fn parse_inner_coord<R: std::io::BufRead>(reader: &mut Reader<R>, wrapper: &str) -> Result<Coord> {
    let mut coord = Coord::<i32>::zero();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(bs) if bs.local_name().as_ref() == "coord" => {
                coord = Coord {
                    x: try_get_attr_raw(&bs, "x")?.unwrap_or(0),
                    y: try_get_attr_raw(&bs, "y")?.unwrap_or(0),
                };
            }
            Event::End(end) if end.local_name().as_ref() == wrapper => break,
            Event::Eof => {
                return Err(Error::UnexpectedEof(Section::CoordinateWrapper));
            }
            _ => {}
        }
    }
    Ok(from_file_coords(coord))
}
