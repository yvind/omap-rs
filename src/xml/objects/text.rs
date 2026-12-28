//! Text objects.

use std::str::FromStr;

use geo_types::Coord;
use quick_xml::Writer;

use super::{parse_file_coords, parse_tags, write_file_coords, write_tags};
use crate::NonNegativeF64;
use crate::objects::{
    BezierPath, HorizontalAlign, Tags, TextGeometry, TextObject, VerticalAlign, WrapBox,
};
use crate::symbols::TextSymbolId;
use crate::xml::reader::{XmlReader, length};
use crate::xml::tag::Tag;
use crate::xml::units::{from_file_coords, from_file_value, to_file_coords, to_file_value};
use crate::xml::{Error, Result};

impl FromStr for HorizontalAlign {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "0" => Ok(Self::Left),
            "1" => Ok(Self::HCenter),
            "2" => Ok(Self::Right),
            _ => Err(Error::Malformed(format!(
                "unknown horizontal alignment {s:?}"
            ))),
        }
    }
}

impl FromStr for VerticalAlign {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "0" => Ok(Self::Baseline),
            "1" => Ok(Self::Top),
            "2" => Ok(Self::VCenter),
            "3" => Ok(Self::Bottom),
            _ => Err(Error::Malformed(format!(
                "unknown vertical alignment {s:?}"
            ))),
        }
    }
}

impl TextObject {
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol: i32,
    ) -> Result<()> {
        let mut size = None;
        let coords = match &self.geometry {
            TextGeometry::Path(path) => return self.beside(path)?.write(writer, symbol),
            TextGeometry::SingleAnchor(anchor) => vec![(to_file_coords(*anchor)?, 0)],
            TextGeometry::WrapBox(wrap_box) => {
                let width = to_file_value(wrap_box.width.get())?;
                let height = to_file_value(wrap_box.height.get())?;
                size = Some(Tag::new("size").attr("width", width).attr("height", height));
                let second = Coord {
                    x: width,
                    y: height,
                };
                vec![(to_file_coords(wrap_box.anchor)?, 0), (second, 0)]
            }
        };
        let h_align = match self.h_align {
            // Mapper cannot justify text. Its last lines are to the left.
            HorizontalAlign::Justified => HorizontalAlign::Left,
            other => other,
        };
        Tag::new("object")
            .attr("type", 4)
            .attr("symbol", symbol)
            .attr("h_align", h_align as u8)
            .attr("v_align", self.v_align as u8)
            .nonzero("rotation", self.rotation)
            .content(writer, |writer| {
                write_tags(writer, &self.tags)?;
                write_file_coords(writer, &coords)?;
                if let Some(size) = size {
                    size.empty(writer)?;
                }
                Tag::new("text").text(writer, &self.text)
            })
    }

    /// This text, which runs along `path`, as a straight one beside it: at the
    /// start, middle or end, as it is aligned. Mapper has no text along a path.
    fn beside(&self, path: &BezierPath) -> Result<Self> {
        let (share, h_align) = match self.h_align {
            HorizontalAlign::Left => (0., HorizontalAlign::Left),
            HorizontalAlign::HCenter | HorizontalAlign::Justified => {
                (0.5, HorizontalAlign::HCenter)
            }
            HorizontalAlign::Right => (1., HorizontalAlign::Right),
        };
        let line = path.to_line_string(NonNegativeF64::clamped_from(0.05))?;
        let steps: Vec<_> = line.lines().collect();
        let length = |step: &geo_types::Line| step.delta().x.hypot(step.delta().y);
        let mut left = share * steps.iter().map(length).sum::<f64>();
        let mut anchor = line.0.first().copied().unwrap_or_default();
        let mut rotation = 0.;
        for step in steps.iter().filter(|step| length(step) > 0.) {
            let along = (left / length(step)).min(1.);
            anchor = step.start + step.delta() * along;
            rotation = step.delta().y.atan2(step.delta().x);
            left -= length(step);
            if left <= 0. {
                break;
            }
        }
        Ok(Self {
            geometry: TextGeometry::SingleAnchor(anchor),
            h_align,
            rotation,
            ..self.clone()
        })
    }

    /// Parse a text object through its closing `object` element.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        symbol: Option<TextSymbolId>,
        h_align: HorizontalAlign,
        v_align: VerticalAlign,
        rotation: f64,
    ) -> Result<Self> {
        let mut tags = Tags::default();
        let mut coords = Vec::new();
        let mut size = None;
        let mut text = String::new();
        reader.children("object", |reader, name, element| {
            match name {
                "tags" => parse_tags(reader, &mut tags)?,
                "coords" => parse_file_coords(&reader.text()?, &mut coords)?,
                "size" => {
                    size = Some((length(element, "width", 0)?, length(element, "height", 0)?));
                }
                "text" => text = reader.text()?,
                _ => (),
            }
            Ok(())
        })?;
        let geometry = match coords[..] {
            [] => return Err(Error::MissingElement("coords")),
            [(anchor, _)] => TextGeometry::SingleAnchor(from_file_coords(anchor)),
            // A box also has its size as a second coordinate.
            [(anchor, _), (second, _), ..] => {
                let side = |value| NonNegativeF64::clamped_from(from_file_value(value));
                let (width, height) = size.unwrap_or_else(|| (side(second.x), side(second.y)));
                TextGeometry::WrapBox(WrapBox {
                    anchor: from_file_coords(anchor),
                    width,
                    height,
                })
            }
        };
        Ok(Self {
            tags,
            symbol,
            geometry,
            text,
            h_align,
            v_align,
            rotation,
        })
    }
}
