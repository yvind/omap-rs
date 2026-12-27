//! Rectangles, which Mapper has as closed lines.

use geo_types::Coord;
use quick_xml::Writer;

use crate::objects::{
    BezierPath, BezierSegment, BezierString, LineObject, RectangleObject, VertexMarks,
};
use crate::symbols::SymbolSet;
use crate::xml::Result;

/// How far the handles of a curve are towards the corner it rounds, to be as
/// near a quarter of a circle as one curve can.
const QUARTER_CIRCLE: f64 = 0.552_284_75;

impl RectangleObject {
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol_set: &SymbolSet,
    ) -> Result<()> {
        let radius = self
            .symbol
            .and_then(|id| symbol_set.rectangle_symbol(id))
            .map_or(0., |symbol| symbol.corner_radius.get());
        let line = LineObject {
            metadata: self.metadata.clone(),
            ..LineObject::new(None, self.outline(radius)?)
        };
        line.write_content(writer, Some(symbol_set.file_index(self.symbol)))
    }

    /// The outline, with its corners rounded by `radius`.
    fn outline(&self, radius: f64) -> Result<BezierPath> {
        let corners = self.corners;
        let length = |side: Coord| side.x.hypot(side.y);
        let sides = [0, 1, 2, 3].map(|index| corners[(index + 1) % 4] - corners[index]);
        let shortest = sides.map(length).into_iter().fold(f64::INFINITY, f64::min);
        let radius = radius.min(shortest / 2.);
        let mut segments = Vec::new();
        for index in 0..4 {
            let (corner, next) = (corners[index], corners[(index + 1) % 4]);
            if radius <= 0. {
                segments.push(BezierSegment::new(corner, None, next));
                continue;
            }
            let along = sides[index] / length(sides[index]) * radius;
            let after = sides[(index + 1) % 4];
            let after = after / length(after) * radius;
            let (from, to) = (next - along, next + after);
            segments.push(BezierSegment::new(corner + along, None, from));
            let handles = (from + along * QUARTER_CIRCLE, to - after * QUARTER_CIRCLE);
            segments.push(BezierSegment::new(from, Some(handles), to));
        }
        let marks = vec![VertexMarks::NONE; segments.len() + 1];
        Ok(BezierPath::from_parts(
            BezierString::new(segments),
            marks,
            true,
        )?)
    }
}
