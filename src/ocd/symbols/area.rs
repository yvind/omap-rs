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
use super::raw::{AreaTail, BaseSymbol, Element, read_elements, symbol_type};
use super::write::{SymbolBytes, Writer};
use super::{ReadSymbol, Reader};
use crate::NonNegativeF64;
use crate::colors::SymbolColor;
use crate::ocd::Result;
use crate::ocd::units::{length, radians, to_tenths_of_degree};
use crate::symbols::{
    AreaOrLineSymbol, AreaSymbol, ClippingOption, CombinedAreaSymbol, Component, FillPattern,
    Irregularity, PointSymbol, SymbolCommon,
};
use crate::warning::Issue;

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

        if tail.hatch_mode != AreaTail::HATCH_NONE && tail.hatch_line_width > 0 {
            let color = self.color(tail.hatch_color);
            let hatch = |angle: i16| FillPattern::LinePattern {
                angle: radians(angle),
                line_spacing: length(tail.hatch_distance),
                line_offset: NonNegativeF64::zero(),
                line_color: color,
                line_width: length(tail.hatch_line_width),
                rotatable: true,
            };
            area.patterns.push(hatch(tail.hatch_angle_1));
            if tail.hatch_mode == AreaTail::HATCH_CROSS {
                area.patterns.push(hatch(tail.hatch_angle_2));
            }
        }

        if tail.structure_mode != AreaTail::STRUCTURE_NONE
            && tail.structure_width > 0
            && tail.structure_height > 0
            && !elements.is_empty()
        {
            self.structure(&mut area, &tail, &elements);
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
        combined.push_component(Component::Private(AreaOrLineSymbol::Area(area)));
        combined.push_component(Component::Public(None));
        let mut read = ReadSymbol::new(combined);
        read.refers_to = Some(tail.border_symbol);
        Ok(read)
    }

    /// Add the structure's point patterns. Shifted rows become two patterns of
    /// twice the row spacing, the second offset by half a row and half a
    /// point, as Mapper reads them.
    fn structure(&mut self, area: &mut AreaSymbol, tail: &AreaTail, elements: &[Element]) {
        let code = area.common.code;
        let clip_options = STRUCTURE_CLIPPING
            .iter()
            .find(|(number, _)| *number == tail.structure_draw)
            .map_or(ClippingOption::ClipElementsAtBoundary, |(_, clipping)| {
                *clipping
            });
        let point = self.point_pattern(code, elements);
        let shifted = tail.structure_mode == AreaTail::STRUCTURE_SHIFTED;
        let rows = if shifted { 2. } else { 1. };
        let line_spacing = length(f64::from(tail.structure_height) * rows);
        // The variation is in percent.
        let irregularity = Irregularity {
            along_rows: NonNegativeF64::clamped_from(f64::from(tail.structure_variation_x) / 100.),
            // Of each of the two patterns, every other row is missing.
            across_rows: NonNegativeF64::clamped_from(
                f64::from(tail.structure_variation_y) / 100. / rows,
            ),
            minimum_distance: length(tail.structure_minimum_distance),
        };
        let pattern = |line_offset, offset_along_line| FillPattern::PointPattern {
            clip_options,
            angle: radians(tail.structure_angle),
            line_spacing,
            line_offset,
            offset_along_line,
            point_distance: length(tail.structure_width),
            point: point.clone(),
            irregularity,
            rotatable: true,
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

/// The ways to draw a structure at the edge of its area, and the clipping they
/// stand for.
const STRUCTURE_CLIPPING: [(u8, ClippingOption); 4] = [
    (0, ClippingOption::ClipElementsAtBoundary),
    (1, ClippingOption::NoClippingIfCompletelyInside),
    (2, ClippingOption::NoClippingIfCenterInside),
    (3, ClippingOption::NoClippingIfPartiallyInside),
];

/// A pattern of lines, to be written as hatching.
struct Hatch {
    angle: f64,
    spacing: NonNegativeF64,
    offset: NonNegativeF64,
    color: SymbolColor,
    width: NonNegativeF64,
}

/// A pattern of points, to be written as a structure.
struct Structure<'a> {
    clipping: ClippingOption,
    angle: f64,
    spacing: NonNegativeF64,
    offset: NonNegativeF64,
    offset_along_line: NonNegativeF64,
    distance: NonNegativeF64,
    irregularity: Irregularity,
    point: &'a PointSymbol,
}

impl Structure<'_> {
    /// Whether `second`, if it draws the same point, fills in the shifted rows
    /// between those of this one.
    fn is_shifted_by(&self, second: &Self) -> bool {
        second.clipping == self.clipping
            && (second.angle - self.angle).abs() < 1e-9
            && second.spacing == self.spacing
            && second.distance == self.distance
            && second.irregularity == self.irregularity
            && (second.offset.get() - self.spacing.get() / 2.).abs() < 0.005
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
        let mut bytes = self.start(number, symbol_type::AREA, common);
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
        let mut hatches = Vec::new();
        let mut structures = Vec::new();
        for pattern in &area.patterns {
            match pattern {
                FillPattern::LinePattern {
                    angle,
                    line_spacing,
                    line_offset,
                    line_color,
                    line_width,
                    rotatable: _,
                } => hatches.push(Hatch {
                    angle: *angle,
                    spacing: *line_spacing,
                    offset: *line_offset,
                    color: *line_color,
                    width: *line_width,
                }),
                FillPattern::PointPattern {
                    clip_options,
                    angle,
                    line_spacing,
                    line_offset,
                    offset_along_line,
                    point_distance,
                    point,
                    irregularity,
                    rotatable: _,
                } => structures.push(Structure {
                    clipping: *clip_options,
                    angle: *angle,
                    spacing: *line_spacing,
                    offset: *line_offset,
                    offset_along_line: *offset_along_line,
                    distance: *point_distance,
                    irregularity: *irregularity,
                    point,
                }),
            }
        }
        self.hatching(&mut bytes, hatches, &mut tail);
        let elements = self.structure(&mut bytes, structures, &mut tail)?;
        bytes.append(&tail)?;
        bytes.append(&elements)?;
        self.finish(bytes, 0, Picture::area(&tail, &elements))
    }

    fn hatching(&mut self, bytes: &mut SymbolBytes, mut hatches: Vec<Hatch>, tail: &mut AreaTail) {
        let code = bytes.code;
        // One that draws nothing does not take the place of one that does.
        hatches.retain(|hatch| {
            self.colors.number(hatch.color).is_some() && bytes.units_u16(hatch.width.get()) > 0
        });
        let Some(first) = hatches.first() else {
            return;
        };
        let Some(color) = self.color(bytes, first.color) else {
            return;
        };
        let mut has_offset = first.offset.get() != 0.;
        tail.hatch_mode = AreaTail::HATCH_SINGLE;
        tail.hatch_color = color;
        tail.hatch_line_width = bytes.units_u16(first.width.get());
        tail.hatch_distance = bytes.units_u16(first.spacing.get());
        tail.hatch_angle_1 = to_tenths_of_degree(first.angle);
        if let Some(second) = hatches.get(1) {
            if second.color == first.color
                && second.spacing == first.spacing
                && second.width == first.width
            {
                tail.hatch_mode = AreaTail::HATCH_CROSS;
                tail.hatch_angle_2 = to_tenths_of_degree(second.angle);
                has_offset |= second.offset.get() != 0.;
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

    fn structure(
        &mut self,
        bytes: &mut SymbolBytes,
        mut structures: Vec<Structure<'_>>,
        tail: &mut AreaTail,
    ) -> Result<Vec<Element>> {
        let code = bytes.code;
        // One that draws nothing does not take the place of one that does.
        structures.retain(|structure| !super::point::is_empty(structure.point));
        let Some(first) = structures.first() else {
            return Ok(Vec::new());
        };
        let elements = self.elements(bytes, first.point, Coord::zero())?;
        let is_shifted = match structures.get(1) {
            Some(second) if first.is_shifted_by(second) => {
                // Only to compare: its colors do not count as used.
                let common = SymbolCommon {
                    code,
                    ..SymbolCommon::default()
                };
                let mut unused = self.start(0, symbol_type::AREA, &common);
                self.elements(&mut unused, second.point, Coord::zero())? == elements
            }
            _ => false,
        };
        let rows = if is_shifted { 2. } else { 1. };
        if first.offset.get() != 0. || first.offset_along_line.get() != 0. {
            self.warnings.symbol(code, Issue::StructureOffsets);
        }
        if structures.len() > if is_shifted { 2 } else { 1 } {
            self.warnings.symbol(code, Issue::MoreThanOneStructure);
        }
        tail.structure_mode = if is_shifted {
            AreaTail::STRUCTURE_SHIFTED
        } else {
            AreaTail::STRUCTURE_ALIGNED
        };
        tail.structure_draw = STRUCTURE_CLIPPING
            .iter()
            .find(|(_, clipping)| *clipping == first.clipping)
            .map_or(0, |(number, _)| *number);
        tail.structure_width = bytes.units_u16(first.distance.get());
        tail.structure_height = bytes.units_u16(first.spacing.get() / rows);
        tail.structure_angle = to_tenths_of_degree(first.angle);
        // In percent.
        let irregularity = first.irregularity;
        tail.structure_variation_x = bytes.fit_u8(irregularity.along_rows.get() * 100.);
        tail.structure_variation_y = bytes.fit_u8(irregularity.across_rows.get() * rows * 100.);
        tail.structure_minimum_distance = bytes.units_u16(irregularity.minimum_distance.get());
        tail.data_size = data_size(&elements)?;
        Ok(elements)
    }
}
