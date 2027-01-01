//! What Mapper has no place for.
//!
//! The rest of the writer approximates these or leaves them out without a word.
//! They are reported here, in one place for the whole map.

use std::borrow::Cow;

use crate::colors::BlendMode;
use crate::objects::{BezierPath, HorizontalAlign, MapObject, TextGeometry, VirtualGap};
use crate::symbols::{
    AreaOrLineSymbol, AreaSymbol, Element, FramingMode, JoinStyle, LineSymbol, OuterDashes,
    PatternKind, PointSymbol, Symbol, SymbolSet, TextSymbol,
};
use crate::warning::{Issue, Warning, Warnings};
use crate::xml::objects::{file_rings, geometry_is_empty};
use crate::{NonNegativeF64, Omap};

/// What writing `map` loses.
pub(in crate::xml) fn of(map: &Omap) -> Vec<Warning> {
    let mut warnings = Warnings::default();
    if map.contour_interval.is_some() {
        warnings.map(Issue::ContourInterval);
    }
    let mut colors = map.color_set.values();
    if colors.any(|color| color.blend_mode() == BlendMode::Multiply) {
        warnings.map(Issue::MultipliedColors);
    }
    for symbol in map.symbol_set.values() {
        for issue in symbol_issues(symbol) {
            warnings.symbol(symbol.code(), issue);
        }
    }
    let lines = map.symbol_set.combined_lines_when_read();
    for (symbol, is_line) in map.symbol_set.values().zip(lines.into_iter().flatten()) {
        let issue = match symbol {
            Symbol::CombinedLine(_) if !is_line => Issue::CombinedLineReadAsArea,
            Symbol::CombinedArea(_) if is_line => Issue::CombinedAreaReadAsLine,
            _ => continue,
        };
        warnings.symbol(symbol.code(), issue);
    }
    for object in map.objects.values() {
        if geometry_is_empty(object) {
            warnings.map(Issue::NoGeometry);
        } else if is_line_without_symbol(object, &map.symbol_set) {
            warnings.map(Issue::LineWithoutSymbol);
        }
        if let MapObject::Text(text) = object
            && matches!(text.geometry, TextGeometry::Path(_))
        {
            warnings.map(Issue::TextObjectAlongPath);
        } else if let MapObject::Text(text) = object
            && text.h_align == HorizontalAlign::Justified
        {
            warnings.map(Issue::JustifiedText);
        }
        for issue in object_issues(paths(object).iter().map(Cow::as_ref)) {
            warnings.map(issue);
        }
    }
    warnings.into_vec()
}

/// Whether `object` is a line, or a rectangle, which is written as one, and has no
/// symbol that can draw it.
fn is_line_without_symbol(object: &MapObject, symbols: &SymbolSet) -> bool {
    match object {
        MapObject::Line(line) => !line.symbol.is_some_and(|id| symbols.contains(id)),
        MapObject::Rectangle(rect) => !rect.symbol.is_some_and(|id| symbols.contains(id)),
        MapObject::Point(_) | MapObject::Area(_) | MapObject::Text(_) => false,
    }
}

/// What Mapper lacks of an object with `paths`, on the map or in a
/// point symbol.
fn object_issues<'a>(paths: impl IntoIterator<Item = &'a BezierPath>) -> Vec<Issue> {
    let mut issues = Vec::new();
    let marks: Vec<_> = paths
        .into_iter()
        .flat_map(BezierPath::vertex_marks)
        .collect();
    if marks.iter().any(|marks| marks.is_single()) {
        issues.push(Issue::SingleVertexMarks);
    }
    if marks.iter().any(|marks| marks.gap != VirtualGap::NONE) {
        issues.push(Issue::VirtualGaps);
    }
    issues
}

/// What Mapper lacks of `symbol`.
fn symbol_issues(symbol: &Symbol) -> Vec<Issue> {
    match symbol {
        Symbol::Point(point) => point_issues(point),
        Symbol::Text(text) => text_issues(text),
        Symbol::Rectangle(rectangle) => {
            let mut issues = vec![Issue::RectangleSymbol];
            if rectangle.grid.is_some() {
                issues.push(Issue::RectangleGrid);
            }
            issues
        }
        Symbol::Line(line) => line_issues(line),
        Symbol::Area(area) => area_issues(area),
        Symbol::CombinedLine(combined) => combined
            .private_components()
            .flat_map(line_issues)
            .collect(),
        Symbol::CombinedArea(combined) => combined
            .private_components()
            .flat_map(|part| match part {
                AreaOrLineSymbol::Line(line) => line_issues(line),
                AreaOrLineSymbol::Area(area) => area_issues(area),
            })
            .collect(),
    }
}

/// What Mapper lacks of a point symbol, in the symbol set or part of another.
fn point_issues(point: &PointSymbol) -> Vec<Issue> {
    let mut issues = Vec::new();
    for element in &point.elements {
        match element {
            Element::Point { symbol, .. } => issues.extend(point_issues(symbol)),
            Element::Line { symbol, object } => {
                issues.extend(line_issues(symbol));
                issues.extend(object_issues([&object.geometry]));
            }
            Element::Area { symbol, object } => {
                issues.extend(area_issues(symbol));
                issues.extend(object_issues(
                    file_rings(&object.geometry).iter().map(Cow::as_ref),
                ));
            }
        }
    }
    issues
}

fn area_issues(area: &AreaSymbol) -> Vec<Issue> {
    let mut issues = Vec::new();
    for pattern in &area.patterns {
        if let PatternKind::Points {
            irregularity,
            point,
            ..
        } = &pattern.kind
        {
            if !irregularity.is_regular() {
                issues.push(Issue::IrregularPattern);
            }
            issues.extend(point_issues(point));
        }
    }
    issues
}

fn text_issues(text: &TextSymbol) -> Vec<Issue> {
    let mut issues = Vec::new();
    if text.follows_path {
        issues.push(Issue::TextSymbolAlongPath);
    }
    if text.weight != TextSymbol::NORMAL && text.weight != TextSymbol::BOLD {
        issues.push(Issue::FontWeight);
    }
    if text.word_spacing != NonNegativeF64::one() {
        issues.push(Issue::WordSpacing);
    }
    if text.first_line_indent.get() != 0. || text.other_lines_indent.get() != 0. {
        issues.push(Issue::TextIndents);
    }
    match text.framing.as_ref().map(|framing| framing.mode) {
        Some(FramingMode::Rectangle { .. }) => issues.push(Issue::RectangleFraming),
        Some(FramingMode::Line { join, .. }) if join != JoinStyle::Miter => {
            issues.push(Issue::FramingJoin);
        }
        _ => (),
    }
    if text.framing_symbol.is_some() {
        issues.push(Issue::FramingSymbol);
    }
    issues
}

fn line_issues(line: &LineSymbol) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mid = line.mid_symbol.as_deref();
    if mid.is_some_and(|mid| mid.second.is_some()) {
        issues.push(Issue::SecondMidSymbol);
    }
    if line.is_dashed && matches!(line.dash_style.outer_dashes, OuterDashes::Custom { .. }) {
        issues.push(Issue::OuterDashes);
    }
    if line.shrinking.is_some() {
        issues.push(Issue::ShrinkingSymbols);
    }
    // The second mid symbol is left out as a whole.
    let kept = [
        mid.map(|mid| &mid.symbol),
        line.start_symbol.as_deref(),
        line.end_symbol.as_deref(),
        line.dash_symbol.as_ref().map(|dash| &dash.symbol),
    ];
    for point in kept.into_iter().flatten() {
        issues.extend(point_issues(point));
    }
    issues
}

/// The paths of a line or an area.
fn paths(object: &MapObject) -> Vec<Cow<'_, BezierPath>> {
    match object {
        MapObject::Line(line) => vec![Cow::Borrowed(&line.geometry)],
        MapObject::Area(area) => file_rings(&area.geometry),
        MapObject::Point(_) | MapObject::Text(_) | MapObject::Rectangle(_) => Vec::new(),
    }
}
