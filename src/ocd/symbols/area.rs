//! Area symbols: a fill, hatching, a structure of point symbols, and a
//! border drawn by another symbol.
//!
//! An area with a border becomes a combined area symbol, as Mapper reads it:
//! the area as its private component, then the border line symbol as its public
//! component, which is resolved once every symbol is read.

use std::io::Cursor;

use binrw::BinRead as _;
use geo_types::Coord;

use super::icon::Picture;
use super::point::data_size;
use super::raw::{
    AreaTail, BaseSymbol, Element, HatchMode, StructureMode, SymbolType, read_elements,
};
use super::write::{SymbolBytes, Writer};
use super::{ReadSymbol, Reader};
use crate::colors::SymbolColor;
use crate::ocd::Result;
use crate::ocd::units::{length, radians, to_tenths_of_degree};
use crate::symbols::{
    AreaOrLineSymbol, AreaSymbol, ClippingOption, CombinedAreaSymbol, Component, FillPattern,
    Irregularity, PatternKind, PointSymbol, SymbolCommon,
};
use crate::warning::Issue;
use crate::{NonNegativeF64, UnitF64};

impl Reader<'_> {
    pub(super) fn area_symbol(
        &mut self,
        common: SymbolCommon,
        base: &BaseSymbol,
        cursor: &mut Cursor<&[u8]>,
    ) -> Result<ReadSymbol> {
        let tail = AreaTail::read_le(cursor)?;
        let elements = read_elements(cursor, tail.data_size)?;
        let code = common.code;

        let mut area = AreaSymbol::new(code, common.name.clone());
        area.common = common.clone();
        area.is_rotatable = base.flags & BaseSymbol::ROTATABLE != 0;
        area.color = if tail.fill_on != 0 {
            self.color(tail.fill_color)
        } else {
            SymbolColor::NoColor
        };

        if tail.hatch_mode != HatchMode::Off && tail.hatch_line_width > 0 {
            let color = self.color(tail.hatch_color);
            let lines = PatternKind::Lines {
                color,
                width: length(tail.hatch_line_width),
            };
            let hatch = |angle: i16| FillPattern {
                angle: radians(angle),
                ..FillPattern::new(length(tail.hatch_distance), lines.clone())
            };
            area.patterns.push(hatch(tail.hatch_angle_1));
            if tail.hatch_mode == HatchMode::Cross {
                area.patterns.push(hatch(tail.hatch_angle_2));
            }
        }

        if tail.structure_mode != StructureMode::Off
            && tail.structure_width > 0
            && tail.structure_height > 0
            && !elements.is_empty()
        {
            self.point_patterns(&mut area, &tail, &elements);
        }

        if tail.border_on == 0 {
            return Ok(ReadSymbol::new(area));
        }
        if tail.border_symbol == base.number {
            self.warnings.symbol(code, Issue::BorderNamesItself);
            return Ok(ReadSymbol::new(area));
        }
        let mut combined = CombinedAreaSymbol::new(code, common.name.clone());
        combined.common = common;
        // The icon is that of the whole.
        area.common.custom_icon = None;
        combined
            .components
            .push(Component::Private(AreaOrLineSymbol::Area(area)));
        combined.components.push(Component::Public(None));
        let mut read = ReadSymbol::new(combined);
        read.refers_to = Some(tail.border_symbol);
        Ok(read)
    }

    /// Add the structure's point patterns. Shifted rows become two patterns of
    /// twice the row spacing, the second offset by half a row and half a
    /// point, as Mapper reads them.
    fn point_patterns(&mut self, area: &mut AreaSymbol, tail: &AreaTail, elements: &[Element]) {
        let code = area.common.code;
        let clip_options = match tail.structure_draw {
            1 => ClippingOption::NoClippingIfCompletelyInside,
            2 => ClippingOption::NoClippingIfCenterInside,
            3 => ClippingOption::NoClippingIfPartiallyInside,
            _ => ClippingOption::ClipElementsAtBoundary,
        };
        let shifted = tail.structure_mode == StructureMode::Shifted;
        let rows = if shifted { 2. } else { 1. };
        let line_spacing = length(f64::from(tail.structure_height) * rows);
        if tail.structure_variation_x > 100 || tail.structure_variation_y > 100 {
            self.warnings.symbol(code, Issue::IrregularityOver100);
        }
        let share = |percent| UnitF64::clamped_from(f64::from(percent) / 100.);
        let irregularity = Irregularity {
            along_rows: share(tail.structure_variation_x),
            across_rows: share(tail.structure_variation_y),
            minimum_distance: length(tail.structure_minimum_distance),
        };
        let point = self.point_pattern(code, elements);
        let pattern = |line_offset, offset_along_line| FillPattern {
            angle: radians(tail.structure_angle),
            line_offset,
            ..FillPattern::new(
                line_spacing,
                PatternKind::Points {
                    point: point.clone(),
                    distance: length(tail.structure_width),
                    offset_along_line,
                    clip_options,
                    irregularity,
                },
            )
        };
        area.patterns
            .push(pattern(NonNegativeF64::zero(), NonNegativeF64::zero()));
        if shifted {
            area.patterns.push(pattern(
                length(tail.structure_height),
                length(f64::from(tail.structure_width) / 2.),
            ));
        }
    }
}

/// A pattern of points, which OCAD calls a structure.
struct PointPattern<'a> {
    pattern: &'a FillPattern,
    point: &'a PointSymbol,
    distance: NonNegativeF64,
    offset_along_line: NonNegativeF64,
    clip_options: ClippingOption,
    irregularity: Irregularity,
}

impl<'a> PointPattern<'a> {
    /// `pattern`, if it is one of points.
    fn of(pattern: &'a FillPattern) -> Option<Self> {
        match &pattern.kind {
            PatternKind::Lines { .. } => None,
            PatternKind::Points {
                point,
                distance,
                offset_along_line,
                clip_options,
                irregularity,
            } => Some(Self {
                pattern,
                point,
                distance: *distance,
                offset_along_line: *offset_along_line,
                clip_options: *clip_options,
                irregularity: *irregularity,
            }),
        }
    }

    /// Whether `second`, if it draws the same point, fills in the shifted rows
    /// between those of this one.
    fn is_shifted_by(&self, second: &Self) -> bool {
        let (rows, second_rows) = (self.pattern, second.pattern);
        second.clip_options == self.clip_options
            && (second_rows.angle - rows.angle).abs() < 1e-9
            && second_rows.line_spacing == rows.line_spacing
            && second.distance == self.distance
            && second.irregularity == self.irregularity
            && (second_rows.line_offset.get() - rows.line_spacing.get() / 2.).abs() < 0.005
            && (second.offset_along_line.get() - self.distance.get() / 2.).abs() < 0.005
    }
}

impl Writer<'_> {
    /// An area symbol, with `border` the number of its border line.
    pub(super) fn area_symbol(
        &mut self,
        number: i32,
        common: &SymbolCommon,
        area: &AreaSymbol,
        border: Option<i32>,
    ) -> Result<usize> {
        let mut bytes = self.start(number, SymbolType::Area, common);
        if area.is_rotatable {
            bytes.base.flags |= BaseSymbol::ROTATABLE;
        }
        if area.minimum_area.get() > 0. {
            self.warnings.map(Issue::MinimumSize);
        }
        let mut tail = AreaTail::default();
        if let Some(color) = self.color(&mut bytes, area.color) {
            tail.fill_on = 1;
            tail.fill_color = color;
        }
        if let Some(border) = border {
            tail.border_on = 1;
            tail.border_symbol = border;
        }
        self.hatching(&mut bytes, &area.patterns, &mut tail);
        let elements = self.point_patterns(&mut bytes, &area.patterns, &mut tail)?;
        bytes.append(&tail)?;
        bytes.append(&elements)?;
        self.finish(bytes, 0, Picture::area(&tail, &elements))
    }

    /// Writes the patterns of lines.
    fn hatching(&mut self, bytes: &mut SymbolBytes, patterns: &[FillPattern], tail: &mut AreaTail) {
        let code = bytes.code;
        // One that draws nothing does not take the place of one that does.
        let mut hatches = Vec::new();
        for pattern in patterns {
            if let PatternKind::Lines { color, width } = pattern.kind
                && self.colors.number(color).is_some()
                && bytes.units_u16(width.get()) > 0
            {
                hatches.push((pattern, color, width));
            }
        }
        let Some(&(first, color, width)) = hatches.first() else {
            return;
        };
        let Some(color) = self.color(bytes, color) else {
            return;
        };
        let mut has_offset = first.line_offset.get() != 0.;
        tail.hatch_mode = HatchMode::Single;
        tail.hatch_color = color;
        tail.hatch_line_width = bytes.units_u16(width.get());
        tail.hatch_distance = bytes.units_u16(first.line_spacing.get());
        tail.hatch_angle_1 = to_tenths_of_degree(first.angle);
        if let Some((second, ..)) = hatches.get(1) {
            if second.kind == first.kind && second.line_spacing == first.line_spacing {
                tail.hatch_mode = HatchMode::Cross;
                tail.hatch_angle_2 = to_tenths_of_degree(second.angle);
                has_offset |= second.line_offset.get() != 0.;
            } else {
                self.warnings.symbol(code, Issue::UnlikeHatches);
            }
        }
        if hatches.len() > 2 {
            self.warnings.symbol(code, Issue::MoreThanTwoHatches);
        }
        if has_offset {
            self.warnings.symbol(code, Issue::HatchOffset);
        }
    }

    /// Writes the patterns of points.
    fn point_patterns(
        &mut self,
        bytes: &mut SymbolBytes,
        patterns: &[FillPattern],
        tail: &mut AreaTail,
    ) -> Result<Vec<Element>> {
        let code = bytes.code;
        // One that draws nothing does not take the place of one that does.
        let patterns: Vec<_> = patterns
            .iter()
            .filter_map(PointPattern::of)
            .filter(|pattern| !super::point::is_empty(pattern.point))
            .collect();
        let Some(first) = patterns.first() else {
            return Ok(Vec::new());
        };
        let elements = self.elements(bytes, first.point, Coord::zero())?;
        let is_shifted = match patterns.get(1) {
            Some(second) if first.is_shifted_by(second) => {
                // Only to compare: its colors do not count as used.
                let common = SymbolCommon {
                    code,
                    ..SymbolCommon::default()
                };
                let mut unused = self.start(0, SymbolType::Area, &common);
                self.elements(&mut unused, second.point, Coord::zero())? == elements
            }
            _ => false,
        };
        let rows = if is_shifted { 2. } else { 1. };
        if first.pattern.line_offset.get() != 0. || first.offset_along_line.get() != 0. {
            self.warnings.symbol(code, Issue::StructureOffsets);
        }
        if patterns.len() > if is_shifted { 2 } else { 1 } {
            self.warnings.symbol(code, Issue::MoreThanOneStructure);
        }
        tail.structure_mode = if is_shifted {
            StructureMode::Shifted
        } else {
            StructureMode::Aligned
        };
        tail.structure_draw = first.clip_options as u8;
        tail.structure_width = bytes.units_u16(first.distance.get());
        tail.structure_height = bytes.units_u16(first.pattern.line_spacing.get() / rows);
        tail.structure_angle = to_tenths_of_degree(first.pattern.angle);
        let irregularity = first.irregularity;
        let percent = |share: UnitF64| (share.get() * 100.).round() as u8;
        tail.structure_variation_x = percent(irregularity.along_rows);
        tail.structure_variation_y = percent(irregularity.across_rows);
        tail.structure_minimum_distance = bytes.units_u16(irregularity.minimum_distance.get());
        tail.data_size = data_size(&elements)?;
        Ok(elements)
    }
}
