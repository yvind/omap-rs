//! Line objects.

use quick_xml::Writer;

use super::{parse_path_object, write_path_object};
use crate::objects::{BezierPath, LineObject};
use crate::symbols::LinePathSymbolId;
use crate::xml::Result;
use crate::xml::reader::XmlReader;

impl LineObject {
    /// Writes the object. Only one in the map names its `symbol`.
    pub(in crate::xml) fn write<W: std::io::Write>(
        &self,
        writer: &mut Writer<W>,
        symbol: Option<i32>,
    ) -> Result<()> {
        write_path_object(writer, symbol, &self.tags, [&self.geometry], None)
    }

    /// Parse a line object through its closing `object` element.
    ///
    /// Mapper can make a line of several paths out of an area with holes. It becomes
    /// a line for each. One without any path becomes an empty line.
    pub(in crate::xml) fn parse<R: std::io::BufRead>(
        reader: &mut XmlReader<R>,
        symbol: Option<LinePathSymbolId>,
    ) -> Result<Vec<Self>> {
        // Lines have a pattern in the file too, where it has no effect.
        let (tags, mut paths, _pattern) = parse_path_object(reader)?;
        if paths.is_empty() {
            paths.push(BezierPath::empty());
        }
        let tags = std::iter::repeat_n(tags, paths.len());
        let lines = tags.zip(paths).map(|(tags, geometry)| Self {
            tags,
            symbol,
            geometry,
        });
        Ok(lines.collect())
    }
}

#[cfg(test)]
mod tests {

    use super::LineObject;
    use crate::{objects::BezierPath, xml::reader::XmlReader};

    /// What a test returns: any error fails it.
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn a_line_of_several_paths_becomes_a_line_for_each() -> TestResult {
        let object = r#"<object type="1"><tags><t k="a">b</t></tags><coords count="5">0 0;1000 0;0 0 18;5 5;7 7 16;</coords></object>"#;
        let (mut reader, _) = XmlReader::open(object.as_bytes())?;
        let lines = LineObject::parse(&mut reader, None)?;

        let closed: Vec<_> = lines.iter().map(|line| line.geometry.is_closed()).collect();
        assert_eq!(closed, [true, false]);
        assert!(lines.iter().all(|line| line.tags.len() == 1));
        Ok(())
    }

    #[test]
    fn a_path_of_a_single_point_is_left_out() -> TestResult {
        let (mut reader, _) =
            XmlReader::open(r#"<object><coords count="1">0 0;</coords></object>"#.as_bytes())?;
        let lines = LineObject::parse(&mut reader, None)?;

        assert_eq!(lines, [LineObject::new(None, BezierPath::empty())]);
        Ok(())
    }
}
