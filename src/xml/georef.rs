//! The `<georeferencing>` section.

use geo_types::Coord;
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};

use crate::geo_referencing::{CrsType, GeoRef};
use crate::xml::reader::{XmlReader, attr, attr_or};
use crate::xml::units::rounded;
use crate::xml::{Error, Result};

impl GeoRef {
    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        let mut bytes_start = BytesStart::new("georeferencing")
            .with_attributes([("scale", self.scale_denominator.to_string().as_str())]);
        let scale_factor = rounded(self.combined_scale_factor(), 12);
        if scale_factor != 1. {
            bytes_start.push_attribute(("grid_scale_factor", scale_factor.to_string().as_str()));
        }
        if self.auxiliary_scale_factor.get() != 1. {
            bytes_start.push_attribute((
                "auxiliary_scale_factor",
                self.auxiliary_scale_factor.get().to_string().as_str(),
            ));
        }
        if self.declination_deg != 0. {
            bytes_start.push_attribute(("declination", self.declination_deg.to_string().as_str()));
        }
        let grivation = rounded(self.grivation_deg(), 12);
        if grivation != 0. {
            bytes_start.push_attribute(("grivation", grivation.to_string().as_str()));
        }

        writer.write_event(Event::Start(bytes_start))?;
        if self.map_ref_point != Coord::zero() {
            // for some reason in mm and not µm, but y is flipped
            writer.write_event(Event::Empty(BytesStart::new("ref_point").with_attributes(
                [
                    ("x", self.map_ref_point.x.to_string().as_str()),
                    ("y", (-self.map_ref_point.y).to_string().as_str()),
                ],
            )))?;
        }

        let is_local_crs = matches!(self.crs_type, CrsType::Local);
        self.crs_type.write(writer)?;
        if self.projected_ref_point != Coord::zero() {
            writer.write_event(Event::Empty(BytesStart::new("ref_point").with_attributes(
                [
                    ("x", self.projected_ref_point.x.to_string().as_str()),
                    ("y", self.projected_ref_point.y.to_string().as_str()),
                ],
            )))?;
        }
        writer.write_event(Event::End(BytesEnd::new("projected_crs")))?;

        if !is_local_crs {
            writer.write_event(Event::Start(
                BytesStart::new("geographic_crs")
                    .with_attributes([("id", "Geographic coordinates")]),
            ))?;
            writer.write_event(Event::Start(
                BytesStart::new("spec").with_attributes([("language", "PROJ.4")]),
            ))?;
            writer.write_event(Event::Text(BytesText::new("+proj=latlong +datum=WGS84")))?;
            writer.write_event(Event::End(BytesEnd::new("spec")))?;
            writer.write_event(Event::Empty(
                BytesStart::new("ref_point_deg").with_attributes([
                    ("lat", self.geographic_ref_point_deg.y.to_string().as_str()),
                    ("lon", self.geographic_ref_point_deg.x.to_string().as_str()),
                ]),
            ))?;
            writer.write_event(Event::End(BytesEnd::new("geographic_crs")))?;
        }

        writer.write_event(Event::End(BytesEnd::new("georeferencing")))?;
        Ok(())
    }

    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        element: &BytesStart<'_>,
    ) -> Result<Self> {
        let scale = attr(element, "scale")?.ok_or(Error::MissingMapScale)?;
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
        Some("Gauss-Krueger, datum: Potsdam") => CrsType::GaussKrueger(parameter?.parse()?),
        Some("EPSG") => CrsType::Epsg(parameter?.parse()?),
        Some("UTM") => CrsType::Utm(parameter?.parse()?),
        Some("Local") => CrsType::Local,
        _ => CrsType::Proj4(spec.ok_or(Error::MissingElement("spec"))?),
    };
    Ok((crs_type, ref_point))
}

impl CrsType {
    pub(in crate::xml) fn write<W: std::io::Write>(&self, writer: &mut Writer<W>) -> Result<()> {
        let (id, proj_str, parameter) = match &self {
            Self::Local => {
                writer.write_event(Event::Start(
                    BytesStart::new("projected_crs").with_attributes([("id", "Local")]),
                ))?;
                return Ok(());
            }
            Self::Epsg(code) => ("EPSG", format!("+init=epsg:{code}"), format!("{code}")),
            Self::Proj4(proj_string) => ("PROJ.4", proj_string.clone(), proj_string.clone()),
            Self::GaussKrueger(code) => {
                let lon = 3 * (code.get() as u16);
                let x = 500_000 + (code.get() as u32 * 1_000_000);
                (
                    "Gauss-Krueger, datum: Potsdam",
                    format!(
                        "+proj=tmerc +lat_0=0 +lon_0={lon} +k=1.000000 +x_0={x} +y_0=0 +ellps=bessel +datum=potsdam +units=m +no_defs"
                    ),
                    format!("{}", code.get()),
                )
            }
            Self::Utm(code) => {
                let (proj_str, param_str) = if code.get() < 0 {
                    (
                        format!("+proj=utm +datum=WGS84 +zone={} +south", code.get().abs()),
                        format!("{} S", code.get().abs()),
                    )
                } else {
                    (
                        format!("+proj=utm +datum=WGS84 +zone={}", code.get().abs()),
                        format!("{} N", code.get().abs()),
                    )
                };
                ("UTM", proj_str, param_str)
            }
        };
        writer.write_event(Event::Start(
            BytesStart::new("projected_crs").with_attributes([("id", id)]),
        ))?;
        writer.write_event(Event::Start(
            BytesStart::new("spec").with_attributes([("language", "PROJ.4")]),
        ))?;
        writer.write_event(Event::Text(BytesText::new(&proj_str)))?;
        writer.write_event(Event::End(BytesEnd::new("spec")))?;
        writer.write_event(Event::Start(BytesStart::new("parameter")))?;
        writer.write_event(Event::Text(BytesText::new(&parameter)))?;
        writer.write_event(Event::End(BytesEnd::new("parameter")))?;

        Ok(())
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
