//! The `<georeferencing>` section.

use geo_types::Coord;
use quick_xml::Writer;
use quick_xml::events::BytesStart;

use crate::geo_referencing::{CrsType, GeoRef};
use crate::xml::reader::{XmlReader, attr, attr_or, parse_text, required};
use crate::xml::tag::Tag;
use crate::xml::units::rounded;
use crate::xml::{Error, Result};

impl GeoRef {
    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        let grid_scale_factor = rounded(self.combined_scale_factor(), 12);
        let auxiliary_scale_factor = self.auxiliary_scale_factor.get();
        let grivation = rounded(self.grivation_deg(), 12);
        Tag::new("georeferencing")
            .attr("scale", self.scale_denominator)
            .optional(
                "grid_scale_factor",
                (grid_scale_factor != 1.).then_some(grid_scale_factor),
            )
            .optional(
                "auxiliary_scale_factor",
                (auxiliary_scale_factor != 1.).then_some(auxiliary_scale_factor),
            )
            .nonzero("declination", self.declination_deg)
            .nonzero("grivation", grivation)
            .content(writer, |writer| {
                if self.map_ref_point != Coord::zero() {
                    // for some reason in mm and not µm, but y is flipped
                    Tag::new("ref_point")
                        .attr("x", self.map_ref_point.x)
                        .attr("y", -self.map_ref_point.y)
                        .empty(writer)?;
                }
                self.write_projected_crs(writer)?;
                if self.crs_type != CrsType::Local {
                    let crs = Tag::new("geographic_crs").attr("id", "Geographic coordinates");
                    crs.content(writer, |writer| {
                        Tag::new("spec")
                            .attr("language", "PROJ.4")
                            .text(writer, "+proj=latlong +datum=WGS84")?;
                        Tag::new("ref_point_deg")
                            .attr("lat", self.geographic_ref_point_deg.y)
                            .attr("lon", self.geographic_ref_point_deg.x)
                            .empty(writer)
                    })?;
                }
                Ok(())
            })
    }

    fn write_projected_crs<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        let (id, parameter) = projected_crs(&self.crs_type);
        let spec = self.crs_type.proj_string().zip(parameter);
        Tag::new("projected_crs")
            .attr("id", id)
            .content(writer, |writer| {
                if let Some((spec, parameter)) = spec {
                    Tag::new("spec")
                        .attr("language", "PROJ.4")
                        .text(writer, &spec)?;
                    Tag::new("parameter").text(writer, &parameter)?;
                }
                if self.projected_ref_point != Coord::zero() {
                    Tag::new("ref_point")
                        .attr("x", self.projected_ref_point.x)
                        .attr("y", self.projected_ref_point.y)
                        .empty(writer)?;
                }
                Ok(())
            })
    }

    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
    ) -> Result<Self> {
        let scale = required(element, "scale")?;
        let auxiliary_scale_factor = attr_or(element, "auxiliary_scale_factor", 1.);
        let grid_scale_factor = attr_or(element, "grid_scale_factor", 1.) / auxiliary_scale_factor;
        let declination_deg = attr(element, "declination")?.unwrap_or(0.);
        let convergence_deg = declination_deg - attr(element, "grivation")?.unwrap_or(0.);

        let mut crs_type = CrsType::Local;
        let mut map_ref_point = Coord::zero();
        let mut projected_ref_point = Coord::zero();
        let mut geographic_ref_point_deg = Coord::zero();
        reader.children("georeferencing", |reader, name, element| {
            match name {
                "projected_crs" => {
                    (crs_type, projected_ref_point) = parse_projected_crs(reader, element)?;
                }
                // Older files also have a `<ref_point>` in it, in radians.
                "geographic_crs" => reader.children("geographic_crs", |_, name, element| {
                    if name == "ref_point_deg" {
                        geographic_ref_point_deg = point(element, "lon", "lat")?;
                    }
                    Ok(())
                })?,
                "ref_point" => {
                    // for some reason in mm and not µm, but y is flipped
                    map_ref_point = point(element, "x", "y")?;
                    map_ref_point.y = -map_ref_point.y;
                }
                _ => (),
            }
            Ok(())
        })?;

        Ok(Self {
            scale_denominator: scale,
            grid_scale_factor: grid_scale_factor.try_into()?,
            auxiliary_scale_factor: auxiliary_scale_factor.try_into()?,
            declination_deg,
            convergence_deg,
            crs_type,
            map_ref_point,
            projected_ref_point,
            geographic_ref_point_deg,
        })
    }
}

/// A point in the units of the file.
fn point(element: &BytesStart<'_>, x: &str, y: &str) -> Result<Coord> {
    Ok(Coord {
        x: attr(element, x)?.unwrap_or(0.),
        y: attr(element, y)?.unwrap_or(0.),
    })
}

fn parse_projected_crs<R: std::io::BufRead>(
    reader: &mut XmlReader<R>,
    element: &BytesStart<'_>,
) -> Result<(CrsType, Coord)> {
    let mut spec = None;
    let mut parameter = None;
    let mut ref_point = Coord::zero();
    reader.children("projected_crs", |reader, name, element| {
        match name {
            "spec" => spec = Some(reader.text()?),
            "parameter" => parameter = Some(reader.text()?),
            "ref_point" => ref_point = point(element, "x", "y")?,
            _ => (),
        }
        Ok(())
    })?;

    let parameter = parameter.ok_or(Error::MissingElement("parameter"));
    let crs_type = match attr::<String>(element, "id")?.as_deref() {
        Some("Gauss-Krueger, datum: Potsdam") => {
            CrsType::GaussKrueger(parse_text(&parameter?, "parameter")?)
        }
        Some("EPSG") => CrsType::Epsg(parse_text(&parameter?, "parameter")?),
        Some("UTM") => CrsType::Utm(parse_text(&parameter?, "parameter")?),
        Some("Local") => CrsType::Local,
        _ => CrsType::Proj4(spec.ok_or(Error::MissingElement("spec"))?),
    };
    Ok((crs_type, ref_point))
}

/// The name Mapper has for the kind of `crs`, and its parameter.
fn projected_crs(crs: &CrsType) -> (&'static str, Option<String>) {
    match crs {
        CrsType::Local => ("Local", None),
        CrsType::Epsg(code) => ("EPSG", Some(code.to_string())),
        CrsType::Proj4(spec) => ("PROJ.4", Some(spec.clone())),
        CrsType::GaussKrueger(code) => (
            "Gauss-Krueger, datum: Potsdam",
            Some(code.get().to_string()),
        ),
        CrsType::Utm(code) => {
            let hemisphere = if code.get() < 0 { 'S' } else { 'N' };
            ("UTM", Some(format!("{} {hemisphere}", code.get().abs())))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use geo_types::Coord;

    use super::{CrsType, GeoRef};
    use crate::{PositiveF64, geo_referencing::UtmCode, xml::reader::XmlReader};

    #[test]
    fn parse_utm() {
        let geo_tag = "<georeferencing scale=\"10000\" auxiliary_scale_factor=\"1.000352\" declination=\"3.29\" grivation=\"2.16\"><projected_crs id=\"UTM\"><spec language=\"PROJ.4\">+proj=utm +datum=WGS84 +zone=32</spec><parameter>32</parameter><ref_point x=\"563000\" y=\"7032000\"/></projected_crs><geographic_crs id=\"Geographic coordinates\"><spec language=\"PROJ.4\">+proj=latlong +datum=WGS84</spec><ref_point_deg lat=\"63.41097085\" lon=\"10.26159582\"/></geographic_crs></georeferencing>";

        let (mut reader, start) =
            XmlReader::open(geo_tag.as_bytes()).expect("read the georeferencing start tag");
        let actual = GeoRef::parse(&mut reader, &start).expect("Test failed");
        let expected = GeoRef {
            scale_denominator: NonZeroU32::new(10_000).expect("the scale is nonzero"),
            grid_scale_factor: PositiveF64::try_from(1. / 1.000352)
                .expect("the grid scale factor is positive"),
            auxiliary_scale_factor: PositiveF64::try_from(1.000352)
                .expect("the auxiliary scale factor is positive"),
            declination_deg: 3.29,
            convergence_deg: 3.29 - 2.16,
            crs_type: CrsType::Utm(UtmCode::new(32).expect("32 is a valid UTM zone")),
            map_ref_point: Coord { x: 0., y: 0. },
            projected_ref_point: Coord {
                x: 563_000.,
                y: 7_032_000.,
            },
            geographic_ref_point_deg: Coord {
                x: 10.26159582,
                y: 63.41097085,
            },
        };

        assert_eq!(actual, expected);
    }

    #[test]
    fn a_rounding_error_is_not_written_as_a_grivation() {
        let mut georef = GeoRef::new(NonZeroU32::new(10_000).expect("the scale is nonzero"));
        georef.declination_deg = 0.3;
        georef.convergence_deg = 0.1 + 0.2;
        assert!(georef.grivation_deg() < 0.);
        let mut writer = quick_xml::Writer::new(Vec::new());
        georef.write(&mut writer).expect("writes");
        let written = String::from_utf8(writer.into_inner()).expect("is UTF-8");
        assert!(!written.contains("grivation"), "{written}");
    }

    #[test]
    fn a_projected_crs_does_not_take_what_comes_after_it() {
        let read = |projected: &str| {
            let xml = format!(
                r#"<georeferencing scale="10000"><projected_crs id="PROJ.4">{projected}</projected_crs><geographic_crs><spec>+proj=latlong</spec></geographic_crs></georeferencing>"#
            );
            let (mut reader, start) = XmlReader::open(xml.as_bytes()).expect("opens");
            GeoRef::parse(&mut reader, &start)
        };
        let point = r#"<ref_point x="1" y="2"/>"#;
        assert!(matches!(
            read(point),
            Err(crate::xml::Error::MissingElement("spec"))
        ));
        let map = read(&format!("{point}<spec>+proj=utm</spec>")).expect("reads");
        assert_eq!(map.crs_type, CrsType::Proj4("+proj=utm".to_owned()));
        assert_eq!(map.projected_ref_point, Coord { x: 1., y: 2. });
    }

    #[test]
    fn a_geographic_point_in_radians_is_not_the_point_on_the_map() {
        let xml = r#"<georeferencing scale="10000"><ref_point x="12.5" y="7"/><geographic_crs><ref_point lat="1.1" lon="0.17"/><ref_point_deg lat="63" lon="10"/></geographic_crs></georeferencing>"#;
        let (mut reader, start) = XmlReader::open(xml.as_bytes()).expect("opens");
        let read = GeoRef::parse(&mut reader, &start).expect("reads");
        assert_eq!(read.map_ref_point, Coord { x: 12.5, y: -7. });
        assert_eq!(read.geographic_ref_point_deg, Coord { x: 10., y: 63. });
    }
}
