use geo_types::{Coord, LineString, Point, Polygon, coord};
use omap::colors::{Cmyk, MixedColor, MixedColorValues, Source, SpotColor, SymbolColor};
use omap::objects::{
    AreaObject, BezierPath, BezierPolygon, BezierSegment, BezierString, HorizontalAlign,
    LineObject, MapObject, PointObject, RectangleObject, TextGeometry, TextObject, VertexMarks,
    VerticalAlign, VirtualGap, WrapBox,
};
use omap::symbols::{
    AreaOrLineSymbol, AreaSymbol, BorderDash, BorderStyle, CapStyle, ClippingOption,
    CombinedAreaSymbol, CombinedLineSymbol, Component, DashStyle, Element, FillPattern, Framing,
    FramingMode, GridNumbering, Irregularity, JoinStyle, LineBelow, LinePathSymbolId, LineSymbol,
    LineSymbolBorder, MidSymbol, MidSymbolPlacement, OuterDashes, PointSymbol, RectangleGrid,
    RectangleSymbol, ShrinkTowards, Shrinking, SwitchedOffSymbols, Symbol, TextMargins, TextSymbol,
};
use omap::templates::{
    ImageTemplate, Template, TemplateCommon, TemplateEntry, TemplateTransform,
    TemplateTransformations,
};
use omap::view::GridUnit;
use omap::{Code, Omap, ocd};

use crate::{add, assert_warns, code, empty_map, mm, symbol_through, through};

/// An empty map with one color. It is not of any ink, as those are read as
/// colors of their own, and handles would change.
fn map() -> (Omap, SymbolColor) {
    let mut map = empty_map();
    let mut black = MixedColor::new("Black", Vec::new());
    let cmyk = Cmyk::new(0., 0., 0., 1.).expect("is CMYK");
    black.values = MixedColorValues::RgbFromCmyk {
        cmyk: Source::Given(cmyk),
    };
    let black = map.color_set.push(black);
    (map, SymbolColor::Color(black))
}

/// Asserts that `symbol` comes through OCAD whole, but for the icon that every
/// symbol gets there.
#[track_caller]
fn assert_kept(symbol: impl Into<Symbol>, map: &Omap) {
    let symbol = symbol.into();
    let (mut read, warnings) = symbol_through("ocd", symbol.clone(), map);
    assert_warns(&warnings, &[]);
    read.common_mut().custom_icon = None;
    assert_eq!(read, symbol);
}

fn written(map: &Omap) -> Vec<u8> {
    let mut bytes = Vec::new();
    ocd::write(map, &mut bytes).expect("writes");
    bytes
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    let word = bytes[at..at + 4].try_into().expect("4 bytes");
    u32::from_le_bytes(word) as usize
}

/// Where the first symbol is.
fn symbol_at(bytes: &[u8]) -> usize {
    u32_at(bytes, u32_at(bytes, 8) + 4)
}

fn line_through_ocad(line: LineSymbol, map: &Omap) -> (LineSymbol, Vec<String>) {
    match symbol_through("ocd", line, map) {
        (Symbol::Line(line), warnings) => (*line, warnings),
        (other, _) => panic!("not a line: {other:?}"),
    }
}

fn area_through_ocad(area: AreaSymbol, map: &Omap) -> (AreaSymbol, Vec<String>) {
    match symbol_through("ocd", area, map) {
        (Symbol::Area(area), warnings) => (*area, warnings),
        (other, _) => panic!("not an area: {other:?}"),
    }
}

fn dashes(length: f64, gap: f64) -> DashStyle {
    DashStyle {
        dash_length: mm(length),
        break_length: mm(gap),
        ..DashStyle::default()
    }
}

/// Pairs of dashes.
fn pairs() -> DashStyle {
    DashStyle {
        dashes_in_group: 2,
        ..dashes(3., 1.)
    }
}

fn border(color: SymbolColor, dashed: Option<(f64, f64)>) -> LineSymbolBorder {
    LineSymbolBorder {
        color,
        width: mm(0.2),
        shift: mm(0.1),
        dashed: dashed.map(|(length, gap)| BorderDash {
            dash_length: mm(length),
            break_length: mm(gap),
        }),
    }
}

fn bordered(color: SymbolColor, border: BorderStyle) -> LineSymbol {
    LineSymbol::new(code(), "bordered")
        .with_color(color)
        .with_line_width(mm(1.))
        .with_border(border)
}

/// The dash length and gap of the line and of its left and right borders.
fn all_dashes(line: &LineSymbol) -> [Option<(f64, f64)>; 3] {
    let own = line.is_dashed.then(|| {
        let dashes = &line.dash_style;
        (dashes.dash_length.get(), dashes.break_length.get())
    });
    let of = |border: &LineSymbolBorder| {
        let dash = border.dashed.as_ref()?;
        Some((dash.dash_length.get(), dash.break_length.get()))
    };
    match line.border.as_deref().expect("has borders") {
        BorderStyle::SymmetricBorder { both } => [own, of(both), of(both)],
        BorderStyle::AsymmetricBorder { left, right } => [own, of(left), of(right)],
    }
}

/// As in Mapper, the borders of a dashed line follow its dashes.
#[test]
fn a_dashed_line_with_borders_stays_dashed() {
    let (map, black) = map();
    let both = border(black, None);
    let line =
        bordered(black, BorderStyle::SymmetricBorder { both }).with_dash_style(dashes(3., 1.));
    let (read, warnings) = line_through_ocad(line, &map);
    assert_warns(&warnings, &[]);
    assert_eq!(all_dashes(&read), [Some((3., 1.)); 3]);
}

#[test]
fn borders_that_draw_nothing_do_not_hide_the_dashes() {
    let (map, black) = map();
    let both = border(SymbolColor::NoColor, None);
    let line =
        bordered(black, BorderStyle::SymmetricBorder { both }).with_dash_style(dashes(3., 1.));
    let (read, warnings) = line_through_ocad(line, &map);
    assert_warns(&warnings, &[]);
    assert!(read.is_dashed);
    assert_eq!(read.dash_style.dash_length, mm(3.));
}

#[test]
fn dashes_that_differ_are_reported() {
    let (map, black) = map();
    let both = border(black, Some((2., 0.5)));
    let line =
        bordered(black, BorderStyle::SymmetricBorder { both }).with_dash_style(dashes(3., 1.));
    let (read, warnings) = line_through_ocad(line, &map);
    assert_warns(&warnings, &["same dashes for a line and its borders"]);
    assert_eq!(all_dashes(&read), [Some((2., 0.5)); 3]);

    let sides = BorderStyle::AsymmetricBorder {
        left: border(black, Some((2., 0.5))),
        right: border(black, Some((5., 1.))),
    };
    let (read, warnings) = line_through_ocad(bordered(black, sides), &map);
    assert_warns(&warnings, &["same dashes for a line and its borders"]);
    assert_eq!(all_dashes(&read), [None, Some((2., 0.5)), Some((2., 0.5))]);

    let right = BorderStyle::AsymmetricBorder {
        left: border(black, None),
        right: border(black, Some((5., 1.))),
    };
    let (_, warnings) = line_through_ocad(bordered(black, right), &map);
    assert_warns(&warnings, &["only the right border"]);
}

#[test]
fn caps_and_groups_of_a_line_with_borders_are_reported() {
    let (map, black) = map();
    let both = border(black, None);
    let line = bordered(black, BorderStyle::SymmetricBorder { both })
        .with_cap_style(CapStyle::Round)
        .with_join_style(JoinStyle::Round)
        .with_dash_style(pairs());
    let (_, warnings) = line_through_ocad(line, &map);
    assert_warns(&warnings, &["flat caps and miter joins", "dash groups"]);
}

#[test]
fn caps_that_ocad_lacks_are_reported() {
    let (mut map, black) = map();
    let line = |width| {
        LineSymbol::new(code(), "line")
            .with_color(black)
            .with_line_width(mm(width))
            .with_cap_style(CapStyle::Square)
    };
    let caps = "line's caps and joins";
    assert_warns(&line_through_ocad(line(1.), &map).1, &[caps]);
    let framed = CombinedLineSymbol::new(code(), "framed");
    let framed = map.symbol_set.add_combined_line_symbol(framed);
    for width in [1., 2.] {
        let part = Component::Private(line(width));
        let added = map.symbol_set.add_line_component(framed, part);
        added.expect("is no cycle");
    }
    assert_warns(&through("ocd", &map).1, &[caps, "framing's caps and joins"]);
}

fn dot(color: SymbolColor, radius: f64) -> PointSymbol {
    let mut dot = PointSymbol::new(Code::default(), "");
    dot.inner_color = color;
    dot.inner_radius = mm(radius);
    dot
}

fn in_gaps(symbol: PointSymbol) -> MidSymbol {
    MidSymbol {
        placement: MidSymbolPlacement::CenterOfGap,
        ..MidSymbol::new(symbol)
    }
}

#[test]
fn the_least_number_of_mid_symbols_is_kept() {
    let (map, black) = map();
    let line = |show_at_least_one, minimum_count, minimum_count_when_closed| {
        LineSymbol::new(code(), "line").with_mid_symbol(MidSymbol {
            show_at_least_one,
            minimum_count,
            minimum_count_when_closed,
            ..in_gaps(dot(black, 0.2))
        })
    };
    assert_kept(line(false, 0, 0), &map);
    assert_kept(line(true, 0, 0), &map);
    assert_kept(line(true, 3, 3), &map);

    let (_, warnings) = line_through_ocad(line(true, 2, 1), &map);
    assert_warns(&warnings, &["minimum number of mid symbols"]);
}

#[test]
fn a_second_mid_symbol_is_kept() {
    let (map, black) = map();
    let line = |placement, first, second| {
        LineSymbol::new(code(), "line").with_mid_symbol(MidSymbol {
            second: Some(dot(black, second)),
            placement,
            ..MidSymbol::new(dot(black, first))
        })
    };
    assert_kept(line(MidSymbolPlacement::CenterOfGap, 0.2, 0.4), &map);

    // OCAD has the mid symbol where this one is second.
    let swapped = line(MidSymbolPlacement::CenterOfDashGroup, 0.2, 0.4);
    let (read, warnings) = line_through_ocad(swapped, &map);
    assert_warns(&warnings, &[]);
    let mid = read.mid_symbol.expect("is kept");
    let radii =
        [Some(mid.symbol), mid.second].map(|symbol| symbol.expect("is kept").inner_radius.get());
    assert_eq!(radii, [0.4, 0.2]);
}

#[test]
fn the_first_and_last_dashes_keep_their_length() {
    let (map, black) = map();
    let custom = |length, break_length| OuterDashes::Custom {
        length: mm(length),
        break_length: mm(break_length),
    };
    let line = |outer_dashes, dashes| {
        LineSymbol::new(code(), "line")
            .with_color(black)
            .with_line_width(mm(0.3))
            .with_dash_style(DashStyle {
                outer_dashes,
                ..dashes
            })
    };
    let (full, half) = (OuterDashes::Full, OuterDashes::Half);
    for outer in [full, half, custom(2., 0.), custom(3., 1.)] {
        assert_kept(line(outer, dashes(3., 1.)), &map);
    }
    for outer in [full, custom(7., 0.5), custom(4., 0.)] {
        assert_kept(line(outer, pairs()), &map);
    }
    // Mid symbols in the dashes need another pattern.
    let with_mid = |outer| {
        line(outer, dashes(3., 1.)).with_mid_symbol(MidSymbol {
            placement: MidSymbolPlacement::CenterOfDashGroup,
            ..MidSymbol::new(dot(black, 0.2))
        })
    };
    assert_kept(with_mid(full), &map);
    assert_kept(with_mid(custom(4., 0.)), &map);
    let (_, warnings) = line_through_ocad(with_mid(half), &map);
    assert_warns(&warnings, &["length of the first and last dashes"]);
}

#[test]
fn symbols_keep_shrinking_along_a_line() {
    let (map, black) = map();
    for (towards, last_size, flag) in [
        (ShrinkTowards::End, 0.5, true),
        (ShrinkTowards::BothEnds, 0.25, false),
        (ShrinkTowards::Start, 0., true),
    ] {
        let mut line = LineSymbol::new(code(), "line").with_mid_symbol(in_gaps(dot(black, 0.2)));
        line.shrinking = Some(Shrinking {
            towards,
            last_size: mm(last_size),
            shrinks_distance: flag,
            shrinks_width: !flag,
        });
        assert_kept(line.clone(), &map);

        // The switch in the file, as OCAD Viewer takes it.
        let mut map = map.clone();
        map.symbol_set.add_line_symbol(line);
        let bytes = written(&map);
        assert_eq!(bytes[symbol_at(&bytes) + 796 + 56], u8::from(flag));
    }
}

#[test]
fn mid_symbols_moved_off_groups_of_dashes_are_reported() {
    let (map, black) = map();
    let line = LineSymbol::new(code(), "line")
        .with_color(black)
        .with_line_width(mm(0.3))
        .with_dash_style(pairs());
    let at = |placement| {
        line.clone().with_mid_symbol(MidSymbol {
            placement,
            ..MidSymbol::new(dot(black, 0.2))
        })
    };
    let in_gaps = at(MidSymbolPlacement::CenterOfGap);
    assert_warns(&line_through_ocad(in_gaps, &map).1, &[]);
    let in_dashes = at(MidSymbolPlacement::CenterOfDashGroup);
    assert_warns(
        &line_through_ocad(in_dashes, &map).1,
        &["moved to the gaps"],
    );
}

#[test]
fn a_dash_symbol_that_changes_at_the_ends_is_reported() {
    let (map, black) = map();
    let line = |suppress_dash_symbol_at_ends| {
        let mut line = LineSymbol::new(code(), "line").with_dash_symbol(dot(black, 0.2));
        line.suppress_dash_symbol_at_ends = suppress_dash_symbol_at_ends;
        line
    };
    let ends = |line: LineSymbol| {
        line.with_start_symbol(dot(black, 0.1))
            .with_end_symbol(dot(black, 0.1))
    };
    let warnings = |line| {
        let mut map = map.clone();
        let _id = map.symbol_set.add_line_symbol(line);
        let warnings = ocd::write(&map, Vec::new()).expect("writes");
        warnings.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    assert_warns(&warnings(line(false)), &[]);
    assert_warns(&warnings(ends(line(true))), &[]);
    assert_warns(&warnings(line(true)), &["also draws the dash symbol"]);
    assert_warns(
        &warnings(ends(line(false))),
        &["does not draw the dash symbol"],
    );
}

/// It draws the same as a dot.
#[test]
fn a_ring_without_a_hole_is_kept_as_a_dot() {
    let (map, black) = map();
    let mut ring = PointSymbol::new(code(), "ring");
    ring.outer_color = black;
    ring.outer_width = mm(0.5);
    let (read, warnings) = symbol_through("ocd", ring, &map);
    assert_warns(&warnings, &[]);
    let Symbol::Point(read) = read else {
        panic!("not a point: {read:?}");
    };
    assert_ne!(read.inner_color, SymbolColor::NoColor);
    assert_eq!(read.inner_radius, mm(0.5));
}

fn hatch(color: SymbolColor, line_offset: f64, angle: f64) -> FillPattern {
    FillPattern::LinePattern {
        angle,
        line_spacing: mm(1.),
        line_offset: mm(line_offset),
        line_color: color,
        line_width: mm(0.1),
        rotatable: true,
    }
}

#[test]
fn a_hatch_that_draws_nothing_does_not_hide_the_next() {
    let (map, black) = map();
    let area = AreaSymbol::new(code(), "area")
        .with_pattern(hatch(SymbolColor::NoColor, 0., 0.))
        .with_pattern(hatch(black, 0., 1.));
    let (read, warnings) = area_through_ocad(area, &map);
    assert_warns(&warnings, &[]);
    assert!(matches!(
        read.patterns.as_slice(),
        [FillPattern::LinePattern { angle, .. }] if (angle - 1.).abs() < 0.001
    ));
}

#[test]
fn the_offset_of_any_hatch_is_reported() {
    let (map, black) = map();
    let area = AreaSymbol::new(code(), "area")
        .with_pattern(hatch(black, 0., 0.))
        .with_pattern(hatch(black, 0.5, 1.));
    assert_warns(&area_through_ocad(area, &map).1, &["hatch offsets"]);
}

#[test]
fn patterns_that_do_not_fit_are_reported() {
    let (map, black) = map();
    let warnings = |patterns: Vec<FillPattern>| {
        let mut area = AreaSymbol::new(code(), "area");
        area.patterns = patterns;
        area_through_ocad(area, &map).1
    };
    let mut wider = hatch(black, 0., 1.);
    if let FillPattern::LinePattern { line_spacing, .. } = &mut wider {
        *line_spacing = mm(2.);
    }
    assert_warns(
        &warnings(vec![hatch(black, 0., 0.), wider]),
        &["differs from the first"],
    );
    let three = [0., 1., 2.].map(|angle| hatch(black, 0., angle));
    assert_warns(&warnings(three.to_vec()), &["at most two hatches"]);
    assert_warns(
        &warnings(vec![dots(dot(black, 0.1), 0.3)]),
        &["point pattern offsets"],
    );
}

fn dots(point: PointSymbol, offset: f64) -> FillPattern {
    FillPattern::PointPattern {
        clip_options: ClippingOption::default(),
        angle: 0.,
        line_spacing: mm(2.),
        line_offset: mm(offset),
        offset_along_line: mm(offset),
        point_distance: mm(2.),
        point,
        irregularity: Irregularity::default(),
        rotatable: true,
    }
}

#[test]
fn rows_of_different_dots_are_not_taken_for_shifted_rows() {
    let (map, black) = map();
    let area = |second| {
        AreaSymbol::new(code(), "area")
            .with_pattern(dots(dot(black, 0.1), 0.))
            .with_pattern(dots(dot(black, second), 1.))
    };
    let mut alike = area(0.1);
    // Only what the dots draw counts.
    if let FillPattern::PointPattern { point, .. } = &mut alike.patterns[1] {
        point.common.name = "second".to_owned();
    }
    let (read, warnings) = area_through_ocad(alike, &map);
    assert_warns(&warnings, &[]);
    assert_eq!(read.patterns.len(), 2);
    let (read, warnings) = area_through_ocad(area(0.5), &map);
    assert_warns(&warnings, &["only one point pattern"]);
    assert_eq!(read.patterns.len(), 1);
}

#[test]
fn an_irregular_pattern_stays_irregular() {
    let (map, black) = map();
    let pattern = |offset| {
        let mut pattern = dots(dot(black, 0.1), offset);
        if let FillPattern::PointPattern { irregularity, .. } = &mut pattern {
            *irregularity = Irregularity {
                along_rows: 30,
                across_rows: 15,
                minimum_distance: mm(0.5),
            };
        }
        pattern
    };
    // Shifted rows too, which are two patterns.
    let area = AreaSymbol::new(code(), "area").with_pattern(pattern(0.));
    assert_kept(area.clone(), &map);
    assert_kept(area.with_pattern(pattern(1.)), &map);
}

#[test]
fn what_text_symbols_lose_is_reported() {
    let (map, black) = map();
    let text = |code| {
        let mut text = TextSymbol::new(code, "text");
        text.color = black;
        text.kerning = false;
        text
    };
    assert_warns(&symbol_through("ocd", text(code()), &map).1, &[]);

    let mut kerned = text(code());
    kerned.kerning = true;
    kerned.font_family = "A font with a name of over 31 bytes".to_owned();
    assert_warns(
        &symbol_through("ocd", kerned, &map).1,
        &["kerning", "font name"],
    );

    let (read, warnings) = symbol_through("ocd", text(Code::default()), &map);
    assert_warns(&warnings, &["symbol number 0"]);
    assert_ne!(read.common().code, Code::default());
}

#[test]
fn text_along_a_path_is_kept() {
    let (mut map, black) = map();
    let mut text = TextSymbol::new(code(), "text").with_color(black);
    text.kerning = false;
    text.follows_path = true;
    text.framing = Some(Framing {
        color: black,
        line_half_width: mm(0.1),
        ..Framing::default()
    });
    let symbol = map.symbol_set.add_text_symbol(text);
    let curve = BezierSegment::new(
        coord! { x: 0., y: 0. },
        Some((coord! { x: 0., y: 1. }, coord! { x: 2., y: 1. })),
        coord! { x: 2., y: 0. },
    );
    let straight = BezierSegment::new(curve.end(), None, coord! { x: 9., y: 0. });
    let path = BezierPath::new(
        BezierString::new(vec![curve, straight]),
        vec![VertexMarks::NONE; 3],
    )
    .expect("is a path");
    let mut texts = Vec::new();
    for (h_align, v_align) in [
        (HorizontalAlign::Left, VerticalAlign::Baseline),
        (HorizontalAlign::Justified, VerticalAlign::Top),
    ] {
        let path = TextGeometry::Path(Box::new(path.clone()));
        let mut object = TextObject::new(Some(symbol), path, "a stream");
        object.h_align = h_align;
        object.v_align = v_align;
        texts.push((
            object.geometry.clone(),
            object.text.clone(),
            h_align,
            v_align,
        ));
        add(&mut map, object);
    }

    let (map, warnings) = through("ocd", &map);
    assert_warns(&warnings, &[]);
    // OCAD aligns text by symbol, so there is one for each.
    assert_eq!(map.symbol_set.len(), 2);
    for (_, symbol) in map.symbol_set.iter_text_symbols() {
        assert!(symbol.follows_path && !symbol.common.is_hidden);
        assert!(symbol.framing.is_some());
    }
    let read: Vec<_> = map
        .iter_all_objects()
        .map(|object| match object {
            MapObject::Text(text) => (
                text.geometry.clone(),
                text.text.clone(),
                text.h_align,
                text.v_align,
            ),
            other => panic!("not a text: {other:?}"),
        })
        .collect();
    assert_eq!(read, texts);
}

#[test]
fn what_only_ordinary_text_has_is_reported_along_a_path() {
    let (mut map, black) = map();
    let frame = map.symbol_set.add_point_symbol(dot(black, 2.));
    let mut text = TextSymbol::new(Code::new(900, 0, 0), "text").with_color(black);
    text.kerning = false;
    text.follows_path = true;
    text.framing_symbol = Some(frame);
    text.line_below = Some(LineBelow {
        color: black,
        width: mm(0.1),
        distance: mm(0.1),
    });
    map.symbol_set.add_text_symbol(text);
    let warnings = ocd::write(&map, Vec::new()).expect("writes");
    let warnings: Vec<_> = warnings
        .iter()
        .map(ToString::to_string)
        .filter(|warning| warning.contains("900"))
        .collect();
    assert_warns(
        &warnings,
        &[
            "cannot frame text along a path",
            "line below text along a path",
        ],
    );
}

/// For ordinary text, OCAD can only justify what is aligned to its bottom.
#[test]
fn justified_text_at_the_top_is_reported() {
    let (mut map, black) = map();
    let mut text = TextSymbol::new(code(), "text").with_color(black);
    text.kerning = false;
    let symbol = map.symbol_set.add_text_symbol(text);
    let anchor = TextGeometry::SingleAnchor(Coord::zero());
    let mut object = TextObject::new(Some(symbol), anchor, "text");
    object.h_align = HorizontalAlign::Justified;
    object.v_align = VerticalAlign::Top;
    assert_warns(&object_warnings(map, object), &["aligned to the left"]);
}

#[test]
fn the_layout_of_text_is_kept() {
    let (mut map, black) = map();
    let mut text = TextSymbol::new(code(), "text").with_color(black);
    text.kerning = false;
    text.weight = 300;
    text.word_spacing = mm(1.25);
    text.first_line_indent = mm(2.);
    text.other_lines_indent = mm(0.5);
    text.custom_tabs = vec![mm(10.), mm(25.)];
    // 10 points.
    text.font_size = mm(10. * 25.4 / 72.);
    assert_kept(text.clone(), &map);

    let symbol = map.symbol_set.add_text_symbol(text);
    let wrap_box = WrapBox {
        anchor: Coord::zero(),
        width: mm(20.),
        height: mm(10.),
    };
    let mut object = TextObject::new(Some(symbol), TextGeometry::WrapBox(wrap_box), "text");
    object.h_align = HorizontalAlign::Justified;
    object.v_align = VerticalAlign::Top;
    add(&mut map, object);

    let (map, warnings) = through("ocd", &map);
    assert_warns(&warnings, &[]);
    let Some(MapObject::Text(object)) = map.iter_all_objects().next() else {
        panic!("no text object");
    };
    assert_eq!(object.h_align, HorizontalAlign::Justified);
}

#[test]
fn the_shadow_of_text_is_kept() {
    let (map, black) = map();
    let mut text = TextSymbol::new(code(), "text").with_color(black);
    text.kerning = false;
    // 10 points.
    text.font_size = mm(10. * 25.4 / 72.);
    text.framing = Some(Framing {
        mode: FramingMode::Shadow,
        color: black,
        shadow_offset: coord! { x: 0.3, y: -0.2 },
        ..Framing::default()
    });
    assert_kept(text, &map);
}

#[test]
fn the_framing_of_text_is_kept() {
    let (mut map, black) = map();
    let frame = dot(black, 2.);
    let frame = map.symbol_set.add_point_symbol(frame);
    let rectangle = Framing {
        mode: FramingMode::Rectangle,
        margins: TextMargins {
            left: mm(0.1),
            bottom: mm(0.2),
            right: mm(0.3),
            top: mm(0.4),
        },
        ..Framing::default()
    };
    let line = Framing {
        mode: FramingMode::Line,
        line_half_width: mm(0.1),
        line_join: JoinStyle::Round,
        ..Framing::default()
    };
    for (minor, framing) in [rectangle, line].into_iter().enumerate() {
        let code = Code::new(101, u16::try_from(minor).expect("is small"), 0);
        let mut text = TextSymbol::new(code, "text").with_color(black);
        text.kerning = false;
        text.framing = Some(Framing {
            color: black,
            ..framing
        });
        text.framing_symbol = Some(frame);
        map.symbol_set.add_text_symbol(text);
    }
    if let Some(frame) = map.symbol_set.point_symbol_mut(frame) {
        frame.common.code = Code::new(900, 0, 0);
    }

    let (read, warnings) = through("ocd", &map);
    assert_warns(&warnings, &[]);
    let framings = |map: &Omap| -> Vec<_> {
        map.symbol_set
            .iter_text_symbols()
            .map(|(_, text)| {
                let framing = text.framing.as_ref().expect("is framed");
                let frame = text.framing_symbol.expect("has a frame");
                (
                    framing.mode,
                    framing.margins,
                    framing.line_half_width,
                    framing.line_join,
                    map.symbol_set
                        .point_symbol(frame)
                        .map(|frame| frame.common.code),
                )
            })
            .collect()
    };
    assert_eq!(framings(&read), framings(&map));
}

/// The icon of the only symbol of a map with `symbol`, as rows from the
/// bottom up.
fn icon(symbol: impl Into<Symbol>, map: &Omap) -> Vec<Vec<u8>> {
    let mut map = map.clone();
    let _id = map.symbol_set.add_symbol(symbol);
    let bytes = written(&map);
    let symbol = symbol_at(&bytes);
    let icon = &bytes[symbol + 184..symbol + 184 + 22 * 22];
    icon.chunks(22).map(<[u8]>::to_vec).collect()
}

/// OCAD shows a symbol without an icon as a black square.
#[test]
fn icons_show_what_symbols_draw() {
    const WHITE: u8 = 124;
    const RED: u8 = 100;
    let mut map = map().0;
    let cmyk = Cmyk::new(0., 1., 1., 0.).expect("is CMYK");
    let red = map.color_set.push(SpotColor::new("Red", "Red", cmyk));
    let red = SymbolColor::Color(red);

    let area = icon(AreaSymbol::new(code(), "area").with_color(red), &map);
    assert!(area.iter().flatten().all(|&pixel| pixel == RED));

    let line = LineSymbol::new(code(), "line")
        .with_color(red)
        .with_line_width(mm(0.8));
    let line = icon(line, &map);
    assert_eq!((line[11][0], line[11][21]), (RED, RED));
    assert_eq!((line[2][11], line[19][11]), (WHITE, WHITE));

    let point = icon(dot(red, 0.5), &map);
    assert_eq!((point[11][11], point[11][0]), (RED, WHITE));

    let text = icon(TextSymbol::new(code(), "text").with_color(red), &map);
    assert!(text.iter().flatten().any(|&pixel| pixel == RED));
    assert_eq!(text[0][0], WHITE);

    let mut thick = RectangleSymbol::new(code(), "thick");
    thick.color = red;
    thick.line_width = mm(3.);
    let thick = icon(thick, &map);
    assert_eq!((thick[11][3], thick[11][11]), (RED, WHITE));

    let nothing = icon(AreaSymbol::new(code(), "nothing"), &map);
    assert!(nothing.iter().flatten().all(|&pixel| pixel == WHITE));
}

/// A picture of 44 by 44 pixels: red above, and below a half transparent
/// black, so gray, with a blue bottom left corner.
fn picture() -> String {
    use base64::Engine as _;
    let mut pixels = Vec::new();
    for y in 0..44 {
        for x in 0..44 {
            pixels.extend(match (x, y) {
                (_, ..22) => [255, 0, 0, 255],
                (..11, 33..) => [0, 0, 255, 255],
                _ => [0, 0, 0, 128],
            });
        }
    }
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, 44, 44);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("writes");
    writer.write_image_data(&pixels).expect("writes");
    writer.finish().expect("writes");
    let file = base64::engine::general_purpose::STANDARD.encode(file);
    format!("data:image/png;base64,{file}")
}

/// Whoever converts a map from OCAD to Mapper gets the icons with it.
#[test]
fn an_icon_is_kept_on_the_way_to_mapper_and_back() {
    let (map, black) = map();
    let line = LineSymbol::new(code(), "line")
        .with_color(black)
        .with_line_width(mm(0.5));
    // One of the parts of a combined symbol has none of its own.
    let both = border(black, None);
    let double = line
        .clone()
        .with_border(BorderStyle::SymmetricBorder { both });
    let mut combined = CombinedLineSymbol::new(code(), "road");
    combined.common.custom_icon = Some(picture());
    let mut set = map.clone();
    let combined = set.symbol_set.add_combined_line_symbol(combined);
    for part in [line, double] {
        set.symbol_set
            .add_line_component(combined, Component::Private(part))
            .expect("is a line");
    }

    let (read, _) = through("ocd", &set);
    let Some(Symbol::CombinedLine(symbol)) = read.symbol_set.values().next() else {
        panic!("not a combined line");
    };
    let icon = symbol.common.custom_icon.clone().expect("has an icon");
    assert!(
        symbol
            .private_components()
            .all(|part| part.common.custom_icon.is_none())
    );

    #[cfg(feature = "xml")]
    let read = {
        let mut mapper = Vec::new();
        omap::xml::write(&read, &mut mapper).expect("writes");
        omap::xml::read(mapper.as_slice()).expect("reads")
    };
    let (back, _) = through("ocd", &read);
    for map in [&read, &back] {
        let symbol = map.symbol_set.values().next().expect("has a symbol");
        assert_eq!(symbol.common().custom_icon.as_ref(), Some(&icon));
    }
}

#[test]
fn a_custom_icon_is_converted() {
    const RED: u8 = 100;
    const GRAY: u8 = 62;
    const BLUE: u8 = 4;
    let mut area = AreaSymbol::new(code(), "area");
    area.common.custom_icon = Some(picture());
    let rows = icon(area.clone(), &map().0);
    assert!(rows[11..].iter().flatten().all(|&pixel| pixel == RED));
    assert_eq!((rows[0][0], rows[0][4]), (BLUE, BLUE));
    assert_eq!((rows[0][6], rows[6][0], rows[10][21]), (GRAY, GRAY, GRAY));
    assert_warns(&area_through_ocad(area.clone(), &map().0).1, &[]);

    area.common.custom_icon = Some("data:image/png;base64,AAAA".to_owned());
    assert_warns(
        &area_through_ocad(area, &map().0).1,
        &["custom icon could not be read"],
    );
}

/// The warnings of writing `map` with `object` in it.
fn object_warnings(mut map: Omap, object: impl Into<MapObject>) -> Vec<String> {
    add(&mut map, object);
    through("ocd", &map).1
}

#[test]
fn box_text_that_moves_to_the_top_is_reported() {
    let text = |v_align| {
        let wrap_box = WrapBox {
            anchor: Coord::zero(),
            width: mm(20.),
            height: mm(10.),
        };
        let mut text = TextObject::new(None, TextGeometry::WrapBox(wrap_box), "text");
        text.v_align = v_align;
        text
    };
    assert_warns(&object_warnings(map().0, text(VerticalAlign::Top)), &[]);
    assert_warns(
        &object_warnings(map().0, text(VerticalAlign::VCenter)),
        &["top of its box"],
    );
}

#[test]
fn tags_are_reported() {
    let mut point = PointObject::new(None, Point::new(0., 0.));
    point
        .metadata
        .tags
        .insert("name".to_owned(), "hill".to_owned());
    assert_warns(&object_warnings(map().0, point), &["object tags"]);
}

#[test]
fn the_origin_of_an_area_pattern_is_reported() {
    let ring = LineString::from(vec![(0., 0.), (9., 0.), (9., 9.), (0., 0.)]);
    let mut area = AreaObject::new(None, Polygon::new(ring, Vec::new()));
    area.pattern_rotation.coord = coord! { x: 1., y: 0. };
    assert_warns(
        &object_warnings(map().0, area),
        &["origins of area patterns"],
    );
}

#[test]
fn scale_factors_and_the_grid_are_reported() {
    let mut map = map().0;
    assert_warns(&through("ocd", &map).1, &[]);
    map.geo_referencing.grid_scale_factor = 0.9996.try_into().expect("is positive");
    map.view.grid.v_spacing *= 2.;
    assert_warns(&through("ocd", &map).1, &["square grids", "scale factors"]);
}

#[test]
fn what_templates_lose_is_reported() {
    let common = TemplateCommon {
        is_open: true,
        name: "a.png".to_owned(),
        path: "a.png".into(),
        relpath: "a.png".into(),
        is_georeferenced: true,
        group: None,
        transformations: Some(TemplateTransformations {
            is_adjusted: false,
            is_adjustment_dirty: false,
            active_transform: TemplateTransform {
                template_shear: 0.1,
                ..TemplateTransform::default()
            },
            other_transform: TemplateTransform::default(),
            passpoints: Vec::new(),
            map_to_template: None,
            template_to_map: None,
            template_to_map_other: None,
        }),
    };
    let mut map = empty_map();
    map.templates.in_front.push(TemplateEntry {
        template: Template::Image(ImageTemplate {
            common,
            crs_spec: None,
        }),
        visibility: Default::default(),
    });
    let expected = ["behind the map", "georeferenced template", "shear"];
    assert_warns(&through("ocd", &map).1, &expected);
}

#[test]
fn imported_objects_keep_their_layer() {
    let layers = [Some("walls"), None, Some("contours\u{e9}"), Some("walls")];
    let mut map = map().0;
    for layer in layers {
        let mut point = PointObject::new(None, Point::new(0., 0.));
        let tags = layer.map(|name| ("Layer".to_owned(), name.to_owned()));
        point.metadata.tags.extend(tags);
        add(&mut map, point);
    }
    let (map, warnings) = through("ocd", &map);
    assert_warns(&warnings, &[]);
    let read: Vec<_> = map
        .iter_all_objects()
        .map(|object| object.metadata().tags.get("Layer").map(String::as_str))
        .collect();
    assert_eq!(read, layers);
}

#[test]
fn a_hidden_object_stays_hidden() {
    let mut map = map().0;
    for is_hidden in [true, false] {
        let mut point = PointObject::new(None, Point::new(0., 0.));
        point.metadata.is_hidden = is_hidden;
        add(&mut map, point);
    }
    let (map, warnings) = through("ocd", &map);
    assert_warns(&warnings, &[]);
    let hidden: Vec<_> = map
        .iter_all_objects()
        .map(|object| object.metadata().is_hidden)
        .collect();
    assert_eq!(hidden, [true, false]);
}

#[test]
fn a_rectangle_keeps_its_grid_and_corners() {
    let (map, black) = map();
    let numbering = |from_bottom| {
        Some(GridNumbering {
            from_bottom,
            unnumbered_cells: 2,
            unnumbered_text: "St".to_owned(),
            // 10 points.
            font_size: mm(10. * 25.4 / 72.),
        })
    };
    let mut symbol = RectangleSymbol::new(code(), "grid");
    symbol.color = black;
    symbol.line_width = mm(0.2);
    symbol.corner_radius = mm(1.);
    // The flags of the grid are those OCAD Viewer draws so.
    for (join_style, rotation, numbering, flags) in [
        (JoinStyle::Round, 0., None, 1),
        (JoinStyle::Bevel, 1., numbering(false), 3),
        (JoinStyle::Miter, -2., numbering(true), 7),
    ] {
        symbol.grid = Some(RectangleGrid {
            cell_width: mm(6.),
            cell_height: mm(5.),
            numbering,
        });
        symbol.join_style = join_style;
        assert_kept(symbol.clone(), &map);

        let mut map = map.clone();
        let id = map.symbol_set.add_rectangle_symbol(symbol.clone());
        let corner = coord! { x: 1., y: 2. };
        let rectangle = RectangleObject::new(Some(id), corner, mm(30.), mm(20.), rotation);
        add(&mut map, rectangle.clone());
        let bytes = written(&map);
        assert_eq!(bytes[symbol_at(&bytes) + 796 + 6], flags);

        let (map, warnings) = through("ocd", &map);
        assert_warns(&warnings, &[]);
        let Some(MapObject::Rectangle(read)) = map.iter_all_objects().next() else {
            panic!("no rectangle");
        };
        assert!(read.symbol.is_some());
        for (read, corner) in read.corners.iter().zip(rectangle.corners) {
            let off = *read - corner;
            assert!(off.x.abs() <= 0.005 + 1e-9 && off.y.abs() <= 0.005 + 1e-9);
        }
    }
}

/// Where a file with one line has what the tests change.
struct LineFile {
    bytes: Vec<u8>,
    /// The line symbol's flags for which point symbols are switched on.
    active_symbols: usize,
    /// The first coordinate of the line object.
    coords: usize,
}

fn line_file() -> LineFile {
    let (mut map, black) = map();
    let line = LineSymbol::new(code(), "line")
        .with_color(black)
        .with_line_width(mm(0.3))
        .with_start_symbol(dot(black, 0.5));
    let symbol = map.symbol_set.add_line_symbol(line);
    let path = LineString::from(vec![(0., 0.), (5., 0.), (9., 9.)]);
    add(&mut map, LineObject::new(Some(symbol.into()), path));
    let mut bytes = Vec::new();
    assert_eq!(ocd::write(&map, &mut bytes).expect("writes"), []);
    let symbol = symbol_at(&bytes);
    let object = u32_at(&bytes, u32_at(&bytes, 12) + 4 + 16);
    LineFile {
        active_symbols: symbol + 796 + 74,
        coords: object + 56,
        bytes,
    }
}

fn read_warnings(bytes: &[u8]) -> (Omap, Vec<String>) {
    let reading = ocd::read(bytes).expect("reads");
    let warnings = reading.warnings.iter().map(ToString::to_string).collect();
    (reading.map, warnings)
}

#[test]
fn a_point_symbol_that_is_switched_off_stays_off() {
    let line = |map: &Omap| match map.symbol_set.values().next() {
        Some(Symbol::Line(line)) => (**line).clone(),
        _ => panic!("no line symbol"),
    };
    let mut file = line_file();
    let (map, warnings) = read_warnings(&file.bytes);
    assert_warns(&warnings, &[]);
    let start = line(&map).start_symbol.expect("is on");

    file.bytes[file.active_symbols] = 0;
    let (map, warnings) = read_warnings(&file.bytes);
    assert_warns(&warnings, &[]);
    let off = line(&map);
    assert_eq!(off.start_symbol, None);
    let switched_off = off.switched_off.as_ref().expect("is kept");
    assert_eq!(switched_off.start.as_ref(), Some(&*start));

    let (map, warnings) = through("ocd", &map);
    assert_warns(&warnings, &[]);
    assert_eq!(line(&map), off);
}

#[test]
fn every_place_for_a_point_symbol_can_be_switched_off() {
    let (map, black) = map();
    let mut line = LineSymbol::new(code(), "line").with_mid_symbol(in_gaps(dot(black, 0.9)));
    line.switched_off = Some(Box::new(SwitchedOffSymbols {
        start: Some(dot(black, 0.1)),
        second_mid: Some(dot(black, 0.2)),
        end: Some(dot(black, 0.3)),
        dash: Some(dot(black, 0.4)),
    }));
    assert_kept(line.clone(), &map);

    let line = line.with_start_symbol(dot(black, 0.8));
    let (_, warnings) = line_through_ocad(line, &map);
    assert_warns(&warnings, &["another one is in its place"]);
}

/// The marks of the vertices of the first object, a line.
fn marks_of_first_line(map: &Omap) -> Vec<VertexMarks> {
    match map.iter_all_objects().next() {
        Some(MapObject::Line(line)) => line.geometry.vertex_marks().to_vec(),
        other => panic!("not a line: {other:?}"),
    }
}

#[test]
fn corner_points_and_dash_points_stay_apart() {
    const CORNER: u8 = 1;
    const DASH: u8 = 8;
    let mut file = line_file();
    // The lowest byte of the y of each point.
    file.bytes[file.coords + 4] |= CORNER;
    file.bytes[file.coords + 8 + 4] |= DASH;
    let (map, warnings) = read_warnings(&file.bytes);
    assert_warns(&warnings, &[]);
    let marks = [
        VertexMarks::CORNER,
        VertexMarks::DASH_POINT,
        VertexMarks::NONE,
    ];
    assert_eq!(marks_of_first_line(&map), marks);

    let (map, warnings) = through("ocd", &map);
    assert_warns(&warnings, &[]);
    assert_eq!(marks_of_first_line(&map), marks);
}

#[test]
fn virtual_gaps_are_kept() {
    let (left, right, line) = (4, 4, 8);
    // The lowest bytes of the first point's x and y.
    for (offset, flag, gap) in [
        (
            0,
            left,
            VirtualGap {
                left_border: true,
                ..VirtualGap::NONE
            },
        ),
        (
            4,
            right,
            VirtualGap {
                right_border: true,
                ..VirtualGap::NONE
            },
        ),
        (
            0,
            line,
            VirtualGap {
                line: true,
                ..VirtualGap::NONE
            },
        ),
    ] {
        let mut file = line_file();
        file.bytes[file.coords + offset] |= flag;
        let (map, warnings) = read_warnings(&file.bytes);
        assert_warns(&warnings, &[]);
        let marks = marks_of_first_line(&map);
        assert_eq!(marks[0], VertexMarks::NONE.with_gap(gap));
        assert!(marks[1..].iter().all(|marks| *marks == VertexMarks::NONE));

        let (map, warnings) = through("ocd", &map);
        assert_warns(&warnings, &[]);
        assert_eq!(marks_of_first_line(&map), marks);
    }
}

/// A dash point in Mapper is both. OCAD has to make it one of them.
#[test]
fn a_dash_point_of_mapper_becomes_what_its_line_needs() {
    let (map, black) = map();
    let plain = LineSymbol::new(code(), "line")
        .with_color(black)
        .with_line_width(mm(0.3));
    let dashed = plain.clone().with_dash_style(DashStyle::default());
    let written = |line: LineSymbol| {
        let mut map = map.clone();
        let symbol = map.symbol_set.add_line_symbol(line);
        let mut path = BezierPath::from(LineString::from(vec![(0., 0.), (5., 0.)]));
        assert!(path.set_vertex_marks(0, VertexMarks::BOTH));
        add(&mut map, LineObject::new(Some(symbol.into()), path));
        let (map, warnings) = through("ocd", &map);
        (marks_of_first_line(&map)[0], warnings)
    };
    assert_eq!(written(plain), (VertexMarks::CORNER, vec![]));
    assert_eq!(written(dashed.clone()), (VertexMarks::DASH_POINT, vec![]));
    let (marks, warnings) = written(dashed.with_dash_symbol(dot(black, 0.2)));
    assert_eq!(marks, VertexMarks::CORNER);
    assert_warns(&warnings, &["both a corner point and a dash point"]);
}

#[test]
fn a_reference_to_a_removed_symbol_is_written_as_none() {
    let mut map = empty_map();
    let id = map
        .symbol_set
        .add_point_symbol(PointSymbol::new(code(), "gone"));
    add(&mut map, PointObject::new(Some(id), Point::new(0., 0.)));
    let _removed = map.symbol_set.remove(id.into());

    let (map, _) = through("ocd", &map);
    let object = map.iter_all_objects().next().expect("is kept");
    assert_eq!(object.symbol(), None);
}

/// An empty point symbol on a line draws nothing, as none does.
#[test]
fn empty_point_symbols_on_a_line_make_no_difference() {
    let written = |line: LineSymbol| {
        let mut map = empty_map();
        let symbol = map.symbol_set.add_line_symbol(line);
        let mut path = BezierPath::from(LineString::from(vec![(0., 0.), (1., 0.)]));
        assert!(path.set_vertex_marks(0, VertexMarks::BOTH));
        add(&mut map, LineObject::new(Some(symbol.into()), path));
        written(&map)
    };
    let line = LineSymbol::new(code(), "dashed").with_dash_style(DashStyle::default());
    let empty = || PointSymbol::new(Code::default(), "");
    let mid = MidSymbol {
        show_at_least_one: false,
        ..MidSymbol::new(empty())
    };
    let with_empty = line.clone().with_mid_symbol(mid).with_dash_symbol(empty());
    assert_eq!(written(with_empty), written(line));
}

/// The codes of the symbols of a map.
fn codes(map: &Omap) -> Vec<Code> {
    map.symbol_set.values().map(|s| s.common().code).collect()
}

#[test]
fn symbols_with_the_same_number_are_renumbered() {
    let mut map = empty_map();
    for code in [
        Code::new(1, 0, 0),
        Code::new(1, 0, 0),
        Code::new(1, 0, 7),
        Code::new(1, 1, 0),
    ] {
        let _id = map.symbol_set.add_symbol(PointSymbol::new(code, "point"));
    }
    let (read, warnings) = through("ocd", &map);
    let same = "another symbol has the same number";
    assert_warns(&warnings, &["code is too long", same, same]);
    // One that no other has is kept.
    let expected = [0, 2, 3, 1].map(|minor| Code::new(1, minor, 0));
    assert_eq!(codes(&read), expected);
}

#[test]
fn a_combined_symbol_is_broken_down_with_its_objects() {
    let (mut map, black) = map();
    let symbols = &mut map.symbol_set;
    let area = |code| AreaSymbol::new(code, "area").with_color(black);
    let own = symbols.add_area_symbol(area(Code::new(1, 0, 0)));
    let combined = CombinedAreaSymbol::new(code(), "combined");
    let combined = symbols.add_combined_area_symbol(combined);
    let line = LineSymbol::new(Code::default(), "line").with_color(black);
    for part in [
        Component::Private(AreaOrLineSymbol::Area(area(Code::default()))),
        Component::Public(Some(own.into())),
        Component::Private(AreaOrLineSymbol::Line(line)),
    ] {
        symbols
            .add_area_component(combined, part)
            .expect("is no cycle");
    }
    let ring = LineString::from(vec![(0., 0.), (9., 0.), (9., 9.), (0., 0.)]);
    let object = AreaObject::new(Some(combined.into()), Polygon::new(ring, Vec::new()));
    add(&mut map, object);

    let (read, warnings) = through("ocd", &map);
    assert_warns(&warnings, &["one symbol per part"]);
    let line = Code::new(101, 1, 0);
    assert_eq!(codes(&read), [Code::new(1, 0, 0), code(), line]);
    let used = read.iter_all_objects().map(|object| {
        let symbol = read.symbol_set.get(object.symbol()?)?;
        Some((symbol.code(), matches!(object, MapObject::Line(_))))
    });
    let expected = [(code(), false), (Code::new(1, 0, 0), false), (line, true)];
    assert!(used.eq(expected.map(Some)), "{:?}", read.parts);
}

/// Each combined symbol has the one before it twice, so counting every part every
/// time would double their number at each step.
#[test]
fn nested_combined_symbols_are_written_once_per_different_part() {
    let mut map = empty_map();
    let symbols = &mut map.symbol_set;
    let mut combine = |parts: Vec<Component<LinePathSymbolId, LineSymbol>>| {
        let combined = CombinedLineSymbol::new(Code::new(101, 0, 0), "nested");
        let id = symbols.add_combined_line_symbol(combined);
        for part in parts {
            symbols.add_line_component(id, part).expect("is no cycle");
        }
        id
    };
    let line = || Component::Private(LineSymbol::new(Code::new(1, 0, 0), "part"));
    let mut top = combine(vec![line(), line(), line(), line()]);
    for _ in 0..40 {
        let part = || Component::Public(Some(top.into()));
        top = combine(vec![part(), part()]);
    }
    let path = LineString::from(vec![(0., 0.), (1., 0.)]);
    add(&mut map, LineObject::new(Some(top.into()), path));

    let (read, _) = through("ocd", &map);
    assert_eq!(read.iter_all_objects().count(), 4);
}

#[test]
fn an_area_without_geometry_is_left_out_with_a_warning() {
    let mut map = empty_map();
    add(&mut map, AreaObject::new(None, BezierPolygon::empty()));
    let (map, warnings) = through("ocd", &map);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(map.iter_all_objects().count(), 0);
}

#[test]
fn text_is_kept_up_to_the_length_ocad_holds() {
    let long = "a".repeat(5000);
    for (given, expected, warns) in [
        ("a\0b", "a b", &[][..]),
        ("\n\na\n\nb\n", "\n\na\n\nb\n", &[]),
        (&long, &long[..4095], &["too long for OCAD"]),
    ] {
        let mut map = empty_map();
        let anchor = TextGeometry::SingleAnchor(Coord::zero());
        add(&mut map, TextObject::new(None, anchor, given));
        let (read, warnings) = through("ocd", &map);
        assert_warns(&warnings, warns);
        let Some(MapObject::Text(text)) = read.iter_all_objects().next() else {
            panic!("no text");
        };
        assert_eq!(text.text, expected);
    }
}

/// What Mapper keeps of symbols and the grid, and OCAD does not.
#[test]
fn what_ocad_has_no_place_for_is_reported_once() {
    let (mut map, black) = map();
    let one = mm(1.);
    for number in [1, 2] {
        let mut line = LineSymbol::new(Code::new(number, 0, 0), "line");
        line.common.is_helper_symbol = true;
        line.common.description = "described".to_owned();
        line.minimum_length = one;
        let _id = map.symbol_set.add_symbol(line);
    }
    let mut point = PointSymbol::new(Code::new(3, 0, 0), "point");
    point.elements.push(Element::Line {
        symbol: Box::new(
            LineSymbol::new(Code::default(), "")
                .with_color(black)
                .with_line_width(one)
                .with_cap_style(CapStyle::Square)
                .with_join_style(JoinStyle::Miter),
        ),
        object: Box::new(LineObject::new(
            None,
            LineString::from(vec![(0., 0.), (1., 0.)]),
        )),
    });
    let _id = map.symbol_set.add_symbol(point);
    let area = AreaSymbol::new(Code::new(4, 0, 0), "area")
        .with_minimum_area(one)
        .with_pattern(FillPattern::LinePattern {
            angle: 0.,
            line_spacing: one,
            line_offset: mm(0.),
            line_color: black,
            line_width: one,
            rotatable: false,
        });
    let area = map.symbol_set.add_area_symbol(area);
    let ring = LineString::from(vec![(0., 0.), (9., 0.), (9., 9.), (0., 0.)]);
    let mut object = AreaObject::new(Some(area.into()), Polygon::new(ring, Vec::new()));
    object.pattern_rotation.rotation = 1.;
    add(&mut map, object);
    map.view.grid.unit = GridUnit::PixelsOnScreen;

    let (_, warnings) = through("ocd", &map);
    let expected = [
        "symbol descriptions",
        "helper symbols",
        "minimum length or area",
        "joins of a line element",
        "rotates all patterns",
        "screen pixels",
    ];
    for expected in expected {
        let found = warnings.iter().filter(|w| w.contains(expected)).count();
        assert_eq!(found, 1, "{expected}: {warnings:?}");
    }
    assert_eq!(warnings.len(), expected.len(), "{warnings:?}");
}

#[test]
fn the_same_problem_of_many_objects_is_reported_once() {
    let mut map = empty_map();
    add(&mut map, PointObject::new(None, Point::new(0., 0.)));
    for _ in 0..3 {
        let anchor = TextGeometry::SingleAnchor(Coord::zero());
        add(&mut map, TextObject::new(None, anchor, "a".repeat(5000)));
    }
    let warnings = ocd::write(&map, Vec::new()).expect("writes");
    assert_eq!(
        warnings,
        [ocd::Warning::Object {
            first_index: 1,
            count: 3,
            issue: ocd::Issue::LongText,
        }]
    );
    assert!(warnings[0].to_string().starts_with("object 1 and 2 more: "));
}

/// OCAD aligns text by symbol, the map by object.
#[test]
fn the_alignment_of_a_text_symbol_without_objects_is_reported() {
    let mut map = empty_map();
    let symbol = map
        .symbol_set
        .add_text_symbol(TextSymbol::new(code(), "text"));
    let mut text = TextObject::new(
        Some(symbol),
        TextGeometry::SingleAnchor(Coord::zero()),
        "text",
    );
    text.h_align = HorizontalAlign::Left;
    text.v_align = VerticalAlign::Top;
    add(&mut map, text);
    let mut bytes = written(&map);
    let warnings = |bytes: &[u8]| ocd::read(bytes).expect("reads").warnings;
    assert_eq!(warnings(&bytes), []);

    // Delete the object.
    let entry = u32_at(&bytes, 12) + 4;
    bytes[entry + 30] = 0;
    assert_eq!(
        warnings(&bytes),
        [ocd::Warning::Symbol {
            code: code(),
            issue: ocd::Issue::UnusedTextAlignment,
        }]
    );
}

#[test]
fn lengths_and_numbers_that_do_not_fit_are_reported() {
    let (map, black) = map();
    let line = |width, dash| {
        LineSymbol::new(code(), "line")
            .with_color(black)
            .with_line_width(mm(width))
            .with_dash_style(dashes(dash, 1.))
    };
    let (read, warnings) = line_through_ocad(line(0.5, 400.), &map);
    assert_warns(&warnings, &["outside the range"]);
    assert_eq!(read.dash_style.dash_length, mm(327.67));
    let (_, warnings) = line_through_ocad(line(0.004, 3.), &map);
    assert_warns(&warnings, &["0.01 mm precision"]);
}
