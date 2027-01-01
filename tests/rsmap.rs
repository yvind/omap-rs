//! A map written as lines of JSON reads back whole, and as the same lines.

#![cfg(feature = "rsmap")]

mod common;

use common::{TestResult, sample_map};
use omap::{
    Code, Entry, NonNegativeF64, Omap,
    format::{Issue, Warning},
    geo_types::{Coord, LineString, Point},
    objects::{
        AreaObject, BezierPath, BezierPolygon, BezierSegment, BezierString, LineObject, MapObject,
        PointObject, TextGeometry, TextObject, VertexMarks, VirtualGap, WrapBox,
    },
    parts::MapPart,
    rsmap::{self, Error},
    symbols::{CapStyle, Element, LineSymbol, PointSymbol},
};

fn c(x: f64, y: f64) -> Coord {
    Coord { x, y }
}

/// A straight and a curved segment with every kind of mark.
fn path() -> TestResult<BezierPath> {
    let segments = vec![
        BezierSegment::new(c(0., 0.), None, c(4.25, 0.)),
        BezierSegment::new(c(4.25, 0.), Some((c(5., 0.), c(6., 1.))), c(6., 0.1 + 0.2)),
    ];
    let gap = VirtualGap {
        right_border: true,
        ..VirtualGap::NONE
    };
    let marks = vec![
        VertexMarks::CORNER.with_gap(VirtualGap::ALL),
        VertexMarks::DASH_POINT.with_gap(gap),
        VertexMarks::NONE,
    ];
    Ok(BezierPath::from_parts(
        BezierString::new(segments),
        marks,
        false,
    )?)
}

/// A map with something of everything the lines have.
fn full_map() -> TestResult<Omap> {
    let mut map = sample_map()?;
    map.notes = "Two\nlines".to_owned();
    map.contour_interval = Some(2.5.try_into()?);
    let mut knoll = PointSymbol::new(Code::new(110, 0, 0), "Elongated knoll");
    let line = map.symbol_set.iter_of::<LineSymbol>().next();
    knoll.elements.push(Element::Line {
        symbol: Box::new(line.ok_or("no line symbol")?.value().clone()),
        object: Box::new(LineObject::new(None, path()?)),
    });
    let _knoll = map.symbol_set.add(knoll);

    let second = map.parts.add(MapPart::new("Second"));
    let mut line = LineObject::new(None, path()?);
    let _old = line.tags.insert("from".to_owned(), "lidar".to_owned());
    map.add_object_to(second, line)?;
    map.add_object(LineObject::new(None, BezierPath::empty()));

    let square = |side: f64| LineString::from(vec![(0., 0.), (side, 0.), (0., side), (0., 0.)]);
    let area = map.symbol_set.iter().find_map(Entry::narrow);
    let polygon = BezierPolygon::new(square(9.).into(), vec![square(2.).into()])?;
    let mut area = AreaObject::new(area, polygon);
    area.pattern_rotation.rotation = 0.5;
    area.pattern_rotation.coord = c(1., -1.);
    map.add_object(area);

    let mut ring = path()?;
    ring.close();
    map.add_object(LineObject::new(None, ring));

    let size = NonNegativeF64::clamped_from(3.);
    let text = map.symbol_set.iter().find_map(Entry::narrow);
    for place in [
        TextGeometry::SingleAnchor(c(1., 2.)),
        TextGeometry::WrapBox(WrapBox {
            anchor: c(1., 2.),
            width: size,
            height: size,
        }),
        TextGeometry::Path(Box::new(path()?)),
    ] {
        map.add_object(TextObject::new(text, place, "Å \"lake\"\n"));
    }
    Ok(map)
}

fn written(map: &Omap) -> TestResult<String> {
    let mut bytes = Vec::new();
    rsmap::write(map, &mut bytes)?;
    Ok(String::from_utf8(bytes)?)
}

fn without_symbol(object: &MapObject) -> MapObject {
    let mut object = object.clone();
    match &mut object {
        MapObject::Point(object) => object.symbol = None,
        MapObject::Line(object) => object.symbol = None,
        MapObject::Area(object) => object.symbol = None,
        MapObject::Text(object) => object.symbol = None,
        MapObject::Rectangle(object) => object.symbol = None,
    }
    object
}

#[test]
fn a_map_reads_back_whole_and_writes_the_same_lines() -> TestResult {
    let map = full_map()?;
    let lines = written(&map)?;
    let reading = rsmap::read(lines.as_bytes())?;
    let read = reading.map;

    assert_eq!(reading.warnings, []);
    assert_eq!(read.objects.len(), map.objects.len());
    for (object, read) in map.objects.values().zip(read.objects.values()) {
        assert_eq!(without_symbol(object), without_symbol(read));
    }
    // What the symbols and parts refer to is in the lines.
    assert_eq!(written(&read)?, lines);
    assert_eq!(read.geo_referencing, map.geo_referencing);
    assert_eq!(read.notes, map.notes);
    assert_eq!(read.symbol_set.name, map.symbol_set.name);
    assert!(read.validate().is_ok());
    Ok(())
}

/// The lines say all of the symbols and colors: Mapper's format, which knows nothing
/// of this one, writes the same for both maps.
#[cfg(feature = "xml")]
#[test]
fn a_bundled_map_is_the_same_to_another_format_afterwards() -> TestResult {
    use omap::Standard;
    let xml = |map: &Omap| -> TestResult<String> {
        let mut bytes = Vec::new();
        omap::xml::write(map, &mut bytes)?;
        Ok(String::from_utf8(bytes)?)
    };
    let mut maps = vec![full_map()?];
    for standard in [
        Standard::Isom15000,
        Standard::Isom10000,
        Standard::Issprom4000,
    ] {
        maps.push(Omap::from_standard(standard));
    }
    for map in maps {
        let mut read = rsmap::read(written(&map)?.as_bytes())?.map;
        // The lines leave it out.
        read.view = map.view.clone();
        assert!(xml(&map)? == xml(&read)?, "{}", map.symbol_set.name);
    }
    Ok(())
}

#[test]
fn a_change_to_one_object_changes_one_line() -> TestResult {
    let map = full_map()?;
    let mut changed = map.clone();
    let id = map.objects.iter().nth(2).ok_or("no object")?.id();
    let object = changed.objects.get_mut(id).ok_or("no object")?;
    let _old = object.tags_mut().insert("a".to_owned(), "b".to_owned());

    let (before, after) = (written(&map)?, written(&changed)?);
    let differ = before.lines().zip(after.lines()).filter(|(a, b)| a != b);
    assert_eq!(differ.count(), 1);
    assert_eq!(before.lines().count(), after.lines().count());
    Ok(())
}

/// Files of version 1 must stay readable. If this fails because a type of the model
/// changed, let its serde form read the old fields too, or raise the version and
/// keep reading this one.
#[test]
fn a_file_of_version_1_reads() -> TestResult {
    let bytes = include_str!("version_1.rsmap");
    let reading = rsmap::read(bytes.as_bytes())?;
    let map = full_map()?;
    assert_eq!(reading.warnings, []);
    assert_eq!(written(&reading.map)?, bytes);
    let line = reading
        .map
        .symbol_set
        .iter_of::<LineSymbol>()
        .find(|line| line.name() == "Erosion gully")
        .ok_or("no gully symbol")?;
    assert_eq!(line.cap_style, CapStyle::Flat);
    assert_eq!(reading.map.color_set.len(), map.color_set.len());
    assert_eq!(reading.map.symbol_set.len(), map.symbol_set.len());
    assert_eq!(reading.map.parts.len(), map.parts.len());
    for (object, read) in map.objects.values().zip(reading.map.objects.values()) {
        assert_eq!(without_symbol(object), without_symbol(read));
    }
    Ok(())
}

/// `lines` with `change` made to the first that starts with `start`.
fn with_line(lines: &str, start: &str, change: impl Fn(&str) -> String) -> String {
    let mut is_done = false;
    let changed = lines.lines().map(|line| {
        if is_done || !line.starts_with(start) {
            return line.to_owned();
        }
        is_done = true;
        change(line)
    });
    let changed: Vec<_> = changed.collect();
    assert!(is_done, "no line {start}");
    changed.join("\n")
}

#[test]
fn what_a_merge_leaves_behind_is_read_with_a_warning() -> TestResult {
    let lines = written(&full_map()?)?;
    let issues = |text: &str| -> TestResult<(usize, Vec<Issue>)> {
        let reading = rsmap::read(text.as_bytes())?;
        assert!(reading.map.validate().is_ok());
        let issues = reading.warnings.iter().map(|warning| match warning {
            Warning::Object { issue, .. } | Warning::Map(issue) => *issue,
            other => panic!("{other}"),
        });
        Ok((reading.map.objects.len(), issues.collect()))
    };
    let all = full_map()?.objects.len();
    let gone = |_: &str| String::new();

    let twice = with_line(&lines, "{\"point\"", |line| format!("{line}\n{line}"));
    assert_eq!(issues(&twice)?, (all + 1, vec![Issue::SameObjectTwice]));

    let open = with_line(&lines, "{\"area\"", |line| line.replace("-9z", "-9"));
    assert_eq!(issues(&open)?, (all, vec![Issue::OpenArea]));

    let without_part = with_line(&lines, "{\"part\"", gone);
    assert_eq!(issues(&without_part)?, (all, vec![Issue::MissingPart]));

    // The line symbol is also a component of the combined line.
    let without_symbol = with_line(&lines, "{\"symbol\"", gone);
    let expected = vec![Issue::MissingSymbol, Issue::MissingReferences];
    assert_eq!(issues(&without_symbol)?, (all, expected));
    Ok(())
}

#[test]
fn reference_fields_require_their_file_kind() {
    let fixture = include_str!("version_1.rsmap");
    let cases = [
        (
            r#"{"color":{"id":4271657446,"#,
            r#"{"@color":4271657445}"#,
            r#"{"@symbol":4271657445}"#,
            5,
        ),
        (
            r#"{"symbol":{"id":4271657451,"#,
            r#"{"@symbol":4271657447}"#,
            r#"{"@color":4271657447}"#,
            10,
        ),
        (
            r#"{"symbol":{"id":4271657447,"#,
            r#"{"@color":4271657445}"#,
            r#"{"origin":1,"item":4271657445}"#,
            6,
        ),
    ];
    for (prefix, reference, replacement, line) in cases {
        let input = with_line(fixture, prefix, |record| {
            record.replace(reference, replacement)
        });
        assert!(matches!(
            rsmap::read(input.as_bytes()),
            Err(Error::Line { line: actual, .. }) if actual == line
        ));
    }
}

#[test]
fn a_symbol_cycle_created_by_a_merge_is_refused() {
    let fixture = include_str!("version_1.rsmap");
    let input = with_line(fixture, r#"{"symbol":{"id":4271657451,"#, |line| {
        line.replace(r#"{"@symbol":4271657447}"#, r#"{"@symbol":4271657451}"#)
    });
    assert!(matches!(
        rsmap::read(input.as_bytes()),
        Err(Error::Invalid(
            omap::ValidationError::CombinedSymbolCycle { .. }
        ))
    ));
}

#[test]
fn line_ends_of_windows_are_read() -> TestResult {
    let lines = written(&full_map()?)?;
    let read = rsmap::read(lines.replace('\n', "\r\n").as_bytes())?.map;
    assert_eq!(written(&read)?, lines);
    Ok(())
}

#[test]
fn a_file_that_cannot_be_read_says_where() -> TestResult {
    let lines = written(&full_map()?)?;
    let error = |text: &str| rsmap::read(text.as_bytes()).expect_err("is refused");

    assert!(matches!(error(""), Error::NotAMap));
    assert!(matches!(
        error("{\"type\":\"FeatureCollection\"}"),
        Error::NotAMap
    ));
    let newer = "{\"map\":{\"version\":2,\"something\":\"new\"}}";
    assert!(matches!(error(newer), Error::NewerVersion(2)));

    let conflict = with_line(&lines, "{\"template_defaults\"", |line| {
        format!("<<<<<<< HEAD\n{line}")
    });
    assert!(matches!(error(&conflict), Error::Conflict { line: 3 }));
    let cut_short = with_line(&lines, "{\"template_defaults\"", |line| {
        line[..20].to_owned()
    });
    assert!(matches!(error(&cut_short), Error::Line { line: 3, .. }));
    let same = with_line(&lines, "{\"part\"", |line| format!("{line}\n{line}"));
    assert!(matches!(error(&same), Error::SameId { .. }));
    let apart = with_line(&lines, "{\"line\"", |line| line.replace("l5 5", "l5 5z"));
    assert!(matches!(error(&apart), Error::Line { .. }));
    Ok(())
}

#[test]
fn a_number_json_does_not_have_is_refused() -> TestResult {
    let mut map = full_map()?;
    map.add_object(PointObject::new(None, Point::new(f64::NAN, 0.)));
    let refused = rsmap::write(&map, std::io::sink());
    assert!(matches!(refused, Err(Error::NotFinite)));

    let mut map = full_map()?;
    map.geo_referencing.declination_deg = f64::INFINITY;
    let refused = rsmap::write(&map, std::io::sink());
    assert!(matches!(refused, Err(Error::Value(_))));
    Ok(())
}
