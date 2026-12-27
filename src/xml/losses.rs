//! What Mapper has no place for.
//!
//! The rest of the writer approximates these or leaves them out without a word.
//! They are reported here, in one place for the whole map.

use crate::colors::BlendMode;
use crate::objects::{
    BezierPath, HorizontalAlign, MapObject, ObjectExtras, TextGeometry, VirtualGap,
};
use crate::symbols::{
    AreaOrLineSymbol, AreaSymbol, Element, FillPattern, FramingMode, JoinStyle, LineSymbol,
    OuterDashes, PointSymbol, Symbol, TextSymbol,
};
use crate::warning::{Issue, Warning, Warnings};
use crate::xml::objects::geometry_is_empty;
use crate::{NonNegativeF64, Omap};

/// What writing `map` loses.
pub(in crate::xml) fn of(map: &Omap) -> Vec<Warning> {
    let mut warnings = Warnings::default();
    let mut colors = map.color_set.values();
    if colors.any(|color| color.blend_mode() == BlendMode::Multiply) {
        warnings.map(Issue::MultipliedColors);
    }
    for symbol in map.symbol_set.values() {
        for issue in symbol_issues(symbol) {
            warnings.symbol(symbol.code(), issue);
        }
    }
    for object in map.iter_all_objects() {
        if geometry_is_empty(object) {
            warnings.map(Issue::NoGeometry);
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
        for issue in object_issues(object.extras(), paths(object)) {
            warnings.map(issue);
        }
    }
    warnings.into_vec()
}

/// What Mapper lacks of an object with `extras` and `paths`, on the map or in a
/// point symbol.
fn object_issues<'a>(
    extras: &ObjectExtras,
    paths: impl IntoIterator<Item = &'a BezierPath>,
) -> Vec<Issue> {
    let mut issues = Vec::new();
    if extras.layer.is_some() {
        issues.push(Issue::Layers);
    }
    if extras.is_hidden {
        issues.push(Issue::HiddenObjects);
    }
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
            Element::Point { symbol, object } => {
                issues.extend(point_issues(symbol));
                issues.extend(object_issues(&object.extras, []));
            }
            Element::Line { symbol, object } => {
                issues.extend(line_issues(symbol));
                issues.extend(object_issues(&object.extras, [&object.geometry]));
            }
            Element::Area { symbol, object } => {
                issues.extend(area_issues(symbol));
                issues.extend(object_issues(&object.extras, object.geometry.rings()));
            }
        }
    }
    issues
}

fn area_issues(area: &AreaSymbol) -> Vec<Issue> {
    let mut issues = Vec::new();
    for pattern in &area.patterns {
        if let FillPattern::PointPattern {
            irregularity,
            point,
            ..
        } = pattern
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
    match &text.framing {
        Some(framing) if framing.mode == FramingMode::Rectangle => {
            issues.push(Issue::RectangleFraming);
        }
        Some(framing)
            if framing.mode == FramingMode::Line && framing.line_join != JoinStyle::Miter =>
        {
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
    if line
        .switched_off
        .as_ref()
        .is_some_and(|off| !off.is_empty())
    {
        issues.push(Issue::SwitchedOffSymbols);
    }
    // The second mid symbol is left out as a whole.
    let kept = [
        mid.map(|mid| &mid.symbol),
        line.start_symbol.as_deref(),
        line.end_symbol.as_deref(),
        line.dash_symbol.as_deref(),
    ];
    for point in kept.into_iter().flatten() {
        issues.extend(point_issues(point));
    }
    issues
}

/// The paths of a line or an area.
fn paths(object: &MapObject) -> Vec<&BezierPath> {
    match object {
        MapObject::Line(line) => vec![&line.geometry],
        MapObject::Area(area) => area.geometry.rings().collect(),
        MapObject::Point(_) | MapObject::Text(_) | MapObject::Rectangle(_) => Vec::new(),
    }
}
