//! What Mapper has no place for is reported when a map is written for it.

use omap::colors::{BlendMode, MixedColor};
use omap::geo_types::{Coord, LineString};
use omap::objects::{
    BezierPath, HorizontalAlign, LineObject, MapObject, RectangleObject, TextGeometry, TextObject,
    VertexMarks,
};
use omap::symbols::{
    AreaSymbol, ClippingOption, CombinedAreaSymbol, CombinedLineSymbol, Component, DashStyle,
    Element, FillPattern, Framing, FramingMode, Irregularity, JoinStyle, LineSymbol, MidSymbol,
    OuterDashes, PatternKind, PointSymbol, RectangleGrid, RectangleSymbol, ShrinkTowards,
    Shrinking, Symbol, TextMargins, TextSymbol,
};
use omap::{Code, Omap, UnitF64};

use crate::{add, assert_warns, code, empty_map, mm, symbol_through, through};

/// A map with `object` in it.
fn map_with(object: impl Into<MapObject>) -> Omap {
    let mut map = empty_map();
    add(&mut map, object);
    map
}

#[test]
fn the_layout_of_text_that_mapper_lacks_is_left_out() {
    let text = TextSymbol::new(code(), "text").with_bold(true);
    let mut changed = text.clone();
    changed.weight = 600;
    changed.follows_path = true;
    changed.word_spacing = mm(1.5);
    changed.other_lines_indent = mm(1.);
    let (read, warnings) = symbol_through("omap", changed, &empty_map());
    assert_warns(
        &warnings,
        &["line text symbols", "weight", "word spacing", "indents"],
    );
    assert_eq!(read, text.into());

    let anchor = TextGeometry::SingleAnchor(Coord::zero());
    let mut object = TextObject::new(None, anchor, "text");
    object.h_align = HorizontalAlign::Justified;
    let (map, warnings) = through("omap", &map_with(object));
    assert_warns(&warnings, &["cannot justify text"]);
    let Some(MapObject::Text(object)) = map.objects.values().next() else {
        panic!("no text");
    };
    assert_eq!(object.h_align, HorizontalAlign::Left);
}

#[test]
fn framing_that_mapper_lacks_is_left_out() {
    let text = TextSymbol::new(code(), "text");
    let framed = |framing| {
        let mut text = text.clone();
        text.framing = Some(framing);
        text
    };
    let rectangle = framed(Framing {
        mode: FramingMode::Rectangle {
            margins: TextMargins::default(),
        },
        ..Framing::default()
    });
    let (read, warnings) = symbol_through("omap", rectangle, &empty_map());
    assert_warns(&warnings, &["text with a rectangle"]);
    assert_eq!(read, text.clone().into());

    let round = framed(Framing {
        mode: FramingMode::Line {
            half_width: mm(0.),
            join: JoinStyle::Round,
        },
        ..Framing::default()
    });
    let (read, warnings) = symbol_through("omap", round, &empty_map());
    assert_warns(&warnings, &["only supports miter joins"]);
    assert_eq!(read, framed(Framing::default()).into());

    let mut map = empty_map();
    let mut text = text;
    text.framing_symbol = Some(map.symbol_set.add(point()));
    map.symbol_set.add(text);
    assert_warns(&through("omap", &map).1, &["text with a point symbol"]);
}

#[test]
fn an_irregular_pattern_becomes_regular() {
    let area = |irregularity| {
        AreaSymbol::new(code(), "area").with_pattern(FillPattern::new(
            mm(1.),
            PatternKind::Points {
                point: point(),
                distance: mm(1.),
                offset_along_line: mm(0.),
                clip_options: ClippingOption::default(),
                irregularity,
            },
        ))
    };
    let (read, warnings) = symbol_through(
        "omap",
        area(Irregularity {
            along_rows: UnitF64::one(),
            ..Irregularity::default()
        }),
        &empty_map(),
    );
    assert_warns(&warnings, &["irregular pattern"]);
    assert_eq!(read, area(Irregularity::default()).into());
}

/// A line has no grid, but can go around rounded corners.
#[test]
fn a_rectangle_becomes_a_closed_line() {
    for (corner_radius, vertices) in [(0., 5), (2., 9), (100., 9)] {
        let mut symbol = RectangleSymbol::new(code(), "frame");
        symbol.corner_radius = mm(corner_radius);
        symbol.grid = Some(RectangleGrid {
            cell_width: mm(1.),
            cell_height: mm(1.),
            numbering: None,
        });
        let mut map = empty_map();
        let symbol = map.symbol_set.add(symbol);
        let mut rectangle = RectangleObject::new(Some(symbol), Coord::zero(), mm(20.), mm(10.), 0.);
        let _old = rectangle.tags.insert("key".to_owned(), String::new());
        add(&mut map, rectangle);

        let (map, warnings) = through("omap", &map);
        assert_warns(
            &warnings,
            &["written as a line symbol", "grids in rectangles"],
        );
        let Some(MapObject::Line(line)) = map.objects.values().next() else {
            panic!("no line");
        };
        assert!(line.symbol.is_some());
        assert_eq!(line.tags.len(), 1);
        let path = &line.geometry;
        assert!(path.is_closed());
        assert_eq!(path.num_vertices(), vertices);
    }
}

/// It is put where it is aligned to, in the direction of the path there.
#[test]
fn text_along_a_path_becomes_straight() {
    use std::f64::consts::FRAC_PI_2;
    let corner = LineString::from(vec![(0., 0.), (10., 0.), (10., 30.)]);
    for (h_align, written, anchor, rotation) in [
        (HorizontalAlign::Left, HorizontalAlign::Left, (0., 0.), 0.),
        (
            HorizontalAlign::Justified,
            HorizontalAlign::HCenter,
            (10., 10.),
            FRAC_PI_2,
        ),
        (
            HorizontalAlign::Right,
            HorizontalAlign::Right,
            (10., 30.),
            FRAC_PI_2,
        ),
    ] {
        let path = TextGeometry::Path(Box::new(corner.clone().into()));
        let mut object = TextObject::new(None, path, "text");
        object.h_align = h_align;
        let (map, warnings) = through("omap", &map_with(object));
        assert_warns(&warnings, &["text along a path"]);
        let Some(MapObject::Text(text)) = map.objects.values().next() else {
            panic!("no text");
        };
        assert_eq!(text.geometry, TextGeometry::SingleAnchor(anchor.into()));
        assert_eq!(text.h_align, written);
        assert!((text.rotation - rotation).abs() < 1e-9);
    }
}

fn point() -> PointSymbol {
    PointSymbol::new(Code::default(), "")
}

#[test]
fn a_second_mid_symbol_is_left_out() {
    let line = LineSymbol::new(code(), "line").with_mid_symbol(MidSymbol::new(point()));
    let (read, warnings) = symbol_through(
        "omap",
        line.clone().with_mid_symbol(MidSymbol {
            second: Some(point()),
            ..MidSymbol::new(point())
        }),
        &empty_map(),
    );
    assert_warns(&warnings, &["second mid symbol"]);
    assert_eq!(read, line.into());
}

#[test]
fn outer_dashes_of_their_own_length_become_full_or_half() {
    let line = |outer_dashes| {
        LineSymbol::new(code(), "line").with_dash_style(DashStyle {
            outer_dashes,
            ..DashStyle::default()
        })
    };
    for (length, nearest) in [(2.5, OuterDashes::Half), (6., OuterDashes::Full)] {
        let custom = OuterDashes::Custom {
            length: mm(length),
            break_length: mm(0.),
        };
        let (read, warnings) = symbol_through("omap", line(custom), &empty_map());
        assert_warns(&warnings, &["dashes at the line ends"]);
        assert_eq!(read, line(nearest).into());
    }
}

#[test]
fn symbols_stop_shrinking_along_a_line() {
    let line = LineSymbol::new(code(), "line").with_mid_symbol(MidSymbol::new(point()));
    let mut shrinking = line.clone();
    shrinking.shrinking = Some(Shrinking {
        towards: ShrinkTowards::End,
        last_size: mm(0.5),
        shrinks_distance: false,
        shrinks_width: false,
    });
    let (read, warnings) = symbol_through("omap", shrinking, &empty_map());
    assert_warns(&warnings, &["shrink symbols along a line"]);
    assert_eq!(read, line.into());
}

#[test]
fn a_corner_or_dash_point_alone_becomes_a_dash_point() {
    for (marks, expected) in [
        (VertexMarks::CORNER_AND_DASH_POINT, &[][..]),
        (VertexMarks::CORNER, &["corner points and dash points"]),
        (VertexMarks::DASH_POINT, &["corner points and dash points"]),
    ] {
        let mut path = BezierPath::from(LineString::from(vec![(0., 0.), (1., 0.)]));
        assert!(path.set_vertex_marks(0, marks));
        let mut map = map_with(LineObject::new(None, path));
        let symbol = map.symbol_set.add(LineSymbol::new(code(), "line"));
        for object in map.objects.values_mut() {
            if let MapObject::Line(line) = object {
                line.symbol = Some(symbol.into());
            }
        }
        let (map, warnings) = through("omap", &map);
        assert_warns(&warnings, expected);
        let Some(MapObject::Line(line)) = map.objects.values().next() else {
            panic!("no line");
        };
        let read = line.geometry.vertex_marks();
        assert_eq!(
            read,
            [VertexMarks::CORNER_AND_DASH_POINT, VertexMarks::NONE]
        );
    }
}

#[test]
fn what_is_lost_inside_point_symbols_is_reported() {
    let line = LineSymbol::new(Code::default(), "").with_mid_symbol(MidSymbol {
        second: Some(point()),
        ..MidSymbol::new(point())
    });
    let path = LineString::from(vec![(0., 0.), (1., 0.)]);
    let with_line = point().with_element(Element::Line {
        symbol: Box::new(line),
        object: Box::new(LineObject::new(None, path)),
    });
    let outer = LineSymbol::new(code(), "").with_start_symbol(with_line.clone());
    for symbol in [Symbol::from(with_line), outer.into()] {
        let (_, warnings) = symbol_through("omap", symbol, &empty_map());
        assert_warns(&warnings, &["second mid symbol"]);
    }
}

#[test]
fn a_multiplied_color_covers_those_below_it() {
    let mut map = empty_map();
    let mut color = MixedColor::new("Blue", Vec::new());
    color.blend_mode = BlendMode::Multiply;
    let _id = map.color_set.add(color);
    let (read, warnings) = through("omap", &map);
    assert_warns(&warnings, &["cannot multiply colors"]);
    let color = read.color_set.values().next().expect("is kept");
    assert_eq!(color.blend_mode(), BlendMode::Normal);
}

/// Mapper has one type for both.
#[test]
fn a_line_that_lost_its_symbol_is_reported() {
    let mut map = empty_map();
    let symbol = map.symbol_set.add(LineSymbol::new(code(), "line"));
    let path = LineString::from(vec![(0., 0.), (5., 0.), (5., 5.)]);
    add(&mut map, LineObject::new(Some(symbol.into()), path));
    assert_warns(&through("omap", &map).1, &[]);

    let _removed = map.symbol_set.remove(symbol);
    let (read, warnings) = through("omap", &map);
    assert_warns(&warnings, &["lines without one are read back as areas"]);
    let object = read.objects.values().next();
    assert!(matches!(object, Some(MapObject::Area(_))));
}

/// Mapper has one type for both, and only the parts tell them apart.
#[test]
fn a_combined_symbol_that_is_read_as_the_other_kind_is_reported() {
    let mut map = empty_map();
    let part = map.symbol_set.add(LineSymbol::new(code(), "part"));
    let component = Component::Public(Some(part.into()));
    let line = CombinedLineSymbol::new(code(), "line").with_component(component);
    let line = map.symbol_set.add(line);
    let path = LineString::from(vec![(0., 0.), (5., 0.), (5., 5.)]);
    add(&mut map, LineObject::new(Some(line.into()), path));
    assert_warns(&through("omap", &map).1, &[]);

    let mut without_part = map.clone();
    let _removed = without_part.symbol_set.remove(part);
    let (read, warnings) = through("omap", &without_part);
    assert_warns(&warnings, &["are read back as areas"]);
    let object = read.objects.values().next();
    assert!(matches!(object, Some(MapObject::Area(_))));

    let component = Component::Public(Some(part.into()));
    let area = CombinedAreaSymbol::new(code(), "area").with_component(component);
    map.symbol_set.add(area);
    assert_warns(&through("omap", &map).1, &["are read back as lines"]);
}
