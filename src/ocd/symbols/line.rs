//! Line symbols.
//!
//! One OCAD line symbol can draw a main line, a framing line around it and a
//! double line with borders. The map model draws each with a line symbol of
//! its own, so a symbol that needs more than one becomes a combined line
//! symbol of private components, as Mapper reads it: main line, then double line,
//! then framing.

use std::io::Cursor;

use binrw::BinRead as _;

use super::icon::Picture;
use super::point::{data_size, extent, is_empty};
use super::raw::{Element, LineTail, read_elements, symbol_type};
use super::write::{LineParts, SymbolBytes, Writer};
use super::{BEVEL_FLAT, LINE_STYLES, PLAIN_LINE_STYLES, Reader, line_style, read_line_style};
use crate::colors::SymbolColor;
use crate::ocd::Result;
use crate::ocd::units::length;
use crate::symbols::{
    BorderDash, BorderStyle, CapStyle, CombinedLineSymbol, Component, DashStyle, JoinStyle,
    LineSymbol, LineSymbolBorder, MidSymbol, MidSymbolPlacement, OuterDashes, PointSymbol,
    ShrinkTowards, Shrinking, SwitchedOffSymbols, Symbol, SymbolCommon,
};
use crate::warning::Issue;
use crate::{Code, NonNegativeF64};

impl Reader<'_> {
    /// A line symbol, or a combined line symbol if it has a framing or double
    /// line besides its main line.
    pub(super) fn line_symbol(
        &mut self,
        common: SymbolCommon,
        cursor: &mut Cursor<&[u8]>,
    ) -> Result<Symbol> {
        let tail = LineTail::read_le(cursor)?;
        let code = common.code;
        let mut main = LineSymbol::new(code, common.name.clone());
        main.common = common.clone();
        self.main_line(&mut main, &tail);
        main.shrinking = self.shrinking(code, &tail);
        self.line_point_symbols(&mut main, &tail, cursor)?;

        // While nothing else draws with the main line, it can be the framing or
        // the double line itself.
        let new_line = || LineSymbol::new(code, common.name.clone());
        let mut framing = None;
        if tail.framing_width > 0 {
            framing = draws_on_its_own(&main).then(new_line);
            self.framing_line(framing.as_mut().unwrap_or(&mut main), &tail);
        }
        let mut double = None;
        if is_visible_double_line(&tail) {
            double = (main.is_dashed || draws_on_its_own(&main)).then(new_line);
            self.double_line(double.as_mut().unwrap_or(&mut main), &tail);
        }

        if tail.double_flags & LineTail::DOUBLE_BACKGROUND_ON != 0 {
            self.warnings.symbol(code, Issue::DoubleLineBackground);
        }

        if framing.is_none() && double.is_none() {
            return Ok(main.into());
        }
        let mut combined = CombinedLineSymbol::new(code, common.name.clone());
        combined.common = common;
        let parts = [
            Some((main, " - main line")),
            double.map(|d| (d, " - double line")),
            framing.map(|f| (f, " - framing")),
        ];
        for (mut part, suffix) in parts.into_iter().flatten() {
            part.common.name.push_str(suffix);
            part.common.is_hidden = false;
            part.common.is_protected = false;
            part.common.custom_icon = None;
            combined.push_component(Component::Private(part));
        }
        Ok(combined.into())
    }

    /// Width, color, caps, joins, offsets and dashes of the main line.
    fn main_line(&mut self, symbol: &mut LineSymbol, tail: &LineTail) {
        let code = symbol.common.code;
        symbol.line_width = length(tail.line_width);
        symbol.color = if tail.line_width > 0 {
            self.color(tail.line_color)
        } else {
            SymbolColor::NoColor
        };
        let (cap_style, join_style) = read_line_style(&LINE_STYLES, tail.line_style)
            .unwrap_or_else(|| {
                self.warnings.symbol(code, Issue::UnknownLineStyle);
                (CapStyle::Flat, JoinStyle::Bevel)
            });
        symbol.cap_style = cap_style;
        // OCAD draws round joins whenever the caps are pointed.
        symbol.join_style = if matches!(cap_style, CapStyle::Pointed) {
            JoinStyle::Round
        } else {
            join_style
        };
        symbol.start_offset = length(tail.distance_from_start);
        symbol.end_offset = length(tail.distance_to_end);
        if tail.main_gap == 0 && tail.secondary_gap == 0 {
            symbol.segment_length = length(tail.main_length);
            symbol.end_length = length(tail.end_length);
        } else if tail.main_length == 0 {
            self.warnings.symbol(code, Issue::DashesWithoutLength);
        } else {
            symbol.is_dashed = true;
            symbol.dash_style = self.dash_style(code, tail);
        }
    }

    /// How the symbols along the line get smaller.
    fn shrinking(&mut self, code: Code, tail: &LineTail) -> Option<Shrinking> {
        let towards = match tail.decrease_mode {
            0 => return None,
            LineTail::DECREASE_TO_END => ShrinkTowards::End,
            LineTail::DECREASE_TO_BOTH_ENDS => ShrinkTowards::BothEnds,
            LineTail::DECREASE_TO_START => ShrinkTowards::Start,
            _ => {
                self.warnings.symbol(code, Issue::UnknownShrinking);
                return None;
            }
        };
        Some(Shrinking {
            towards,
            last_size: NonNegativeF64::clamped_from(f64::from(tail.decrease_symbol_size) / 100.),
            shrinks_distance: tail.decrease_distance != 0,
            shrinks_width: tail.decrease_width != 0,
        })
    }

    /// The dash pattern of a dashed line, read as Mapper reads it.
    fn dash_style(&mut self, code: Code, tail: &LineTail) -> DashStyle {
        let main_length = i32::from(tail.main_length);
        let end_length = i32::from(tail.end_length);
        let end_length_is_half = (main_length - 2 * end_length).abs() <= 1;
        let custom = |end_length: f64, end_gap: i16| OuterDashes::Custom {
            length: length(end_length),
            break_length: length(end_gap),
        };
        if tail.main_gap == 0 {
            // Only the secondary gap: one dash per group, the gap swapped. Half
            // a main length at the ends is what Mapper writes for full dashes.
            if end_length != 0 && tail.end_gap != 0 {
                self.warnings.symbol(code, Issue::EndGap);
            }
            let dash_length = f64::from(main_length - i32::from(tail.secondary_gap));
            return DashStyle {
                dash_length: length(dash_length),
                break_length: length(tail.secondary_gap),
                outer_dashes: if end_length == 0 || end_length_is_half {
                    OuterDashes::Full
                } else {
                    // The first dash goes on until the gap in the next length.
                    custom(f64::from(end_length) + dash_length / 2., 0)
                },
                ..DashStyle::default()
            };
        }
        let is_full =
            end_length == 0 || (end_length == main_length && tail.end_gap == tail.secondary_gap);
        if tail.secondary_gap == 0 {
            return DashStyle {
                dash_length: length(tail.main_length),
                break_length: length(tail.main_gap),
                outer_dashes: if is_full {
                    OuterDashes::Full
                } else if end_length_is_half && tail.end_gap == 0 {
                    OuterDashes::Half
                } else {
                    custom(f64::from(end_length), tail.end_gap)
                },
                ..DashStyle::default()
            };
        }
        let in_group_break = i32::from(tail.secondary_gap);
        DashStyle {
            dash_length: length(f64::from(main_length - in_group_break) / 2.),
            break_length: length(tail.main_gap),
            dashes_in_group: 2,
            in_group_break_length: length(in_group_break),
            outer_dashes: if is_full {
                OuterDashes::Full
            } else {
                custom(f64::from(end_length), tail.end_gap)
            },
        }
    }

    /// The point symbols along the line, at its corners and at its ends,
    /// which follow the line symbol in the file.
    fn line_point_symbols(
        &mut self,
        symbol: &mut LineSymbol,
        tail: &LineTail,
        cursor: &mut Cursor<&[u8]>,
    ) -> Result<()> {
        let code = symbol.common.code;
        // Each symbol is on, or off, or not there.
        let mut slot = |size, is_on: bool| -> Result<_> {
            let elements = read_elements(cursor, size)?;
            let point = (!elements.is_empty()).then(|| self.point_pattern(code, &elements));
            Ok(if is_on { (point, None) } else { (None, point) })
        };
        let is_active = |flag| tail.active_symbols & flag != 0;
        let (primary, _) = slot(tail.primary_data_size, true)?;
        let (secondary, second_mid) =
            slot(tail.secondary_data_size, is_active(LineTail::USE_SECONDARY))?;
        let (corner, dash) = slot(tail.corner_data_size, is_active(LineTail::USE_CORNER))?;
        let (start, start_off) = slot(tail.start_data_size, is_active(LineTail::USE_START))?;
        let (end, end_off) = slot(tail.end_data_size, is_active(LineTail::USE_END))?;
        let off = SwitchedOffSymbols {
            start: start_off,
            second_mid,
            end: end_off,
            dash,
        };
        symbol.switched_off = (!off.is_empty()).then(|| Box::new(off));

        // With only a secondary gap, Mapper swaps the gaps.
        let gaps_swapped = tail.secondary_gap != 0 && tail.main_gap == 0 && tail.main_length != 0;
        let placement = if gaps_swapped == primary.is_some() {
            MidSymbolPlacement::CenterOfDashGroup
        } else {
            MidSymbolPlacement::CenterOfGap
        };
        let mid = match primary {
            Some(primary) => Some(MidSymbol {
                second: secondary,
                symbols_per_spot: u16::try_from(tail.primary_symbol_count).unwrap_or(0),
                distance: length(tail.primary_symbol_distance),
                placement,
                ..mid_symbol(primary, tail)
            }),
            None => secondary.map(|secondary| MidSymbol {
                placement,
                ..mid_symbol(secondary, tail)
            }),
        };
        symbol.mid_symbol = mid.map(Box::new);
        symbol.start_symbol = start.map(Box::new);
        symbol.end_symbol = end.map(Box::new);
        if let Some(corner) = corner {
            // OCAD leaves out the corner symbol at the ends when the line has
            // both a start and an end symbol.
            let suppress = symbol.start_symbol.is_some() && symbol.end_symbol.is_some();
            symbol.suppress_dash_symbol_at_ends = suppress;
            symbol.dash_symbol = Some(Box::new(corner));
        }
        Ok(())
    }

    /// Make `symbol` the framing line.
    fn framing_line(&mut self, symbol: &mut LineSymbol, tail: &LineTail) {
        symbol.line_width = length(tail.framing_width);
        symbol.color = self.color(tail.framing_color);
        match read_line_style(PLAIN_LINE_STYLES, tail.framing_style) {
            Some(style) => (symbol.cap_style, symbol.join_style) = style,
            None => self
                .warnings
                .symbol(symbol.common.code, Issue::UnknownFramingLineStyle),
        }
    }

    /// Make `symbol` the double line: its filling, borders and their dashes.
    fn double_line(&mut self, symbol: &mut LineSymbol, tail: &LineTail) {
        symbol.line_width = length(tail.double_width);
        symbol.color = if tail.double_width > 0 && tail.double_flags & LineTail::DOUBLE_FILL_ON != 0
        {
            self.color(tail.double_fill_color)
        } else {
            SymbolColor::NoColor
        };
        symbol.cap_style = CapStyle::Flat;
        symbol.join_style = JoinStyle::Miter;

        let dashed = tail.double_gap > 0 && tail.double_mode != LineTail::DOUBLE_CONTINUOUS;
        let dash = || BorderDash {
            dash_length: length(tail.double_length),
            break_length: length(tail.double_gap),
        };
        let left = LineSymbolBorder {
            color: self.border_color(tail.double_left_width, tail.double_left_color),
            width: length(tail.double_left_width),
            shift: length(f64::from(tail.double_left_width) / 2.),
            dashed: dashed.then(dash),
        };
        let right = LineSymbolBorder {
            color: self.border_color(tail.double_right_width, tail.double_right_color),
            width: length(tail.double_right_width),
            shift: length(f64::from(tail.double_right_width) / 2.),
            dashed: (dashed && tail.double_mode != LineTail::DOUBLE_LEFT_DASHED).then(dash),
        };
        if dashed && tail.double_mode == LineTail::DOUBLE_ALL_DASHED {
            symbol.is_dashed = true;
            symbol.dash_style = DashStyle {
                dash_length: length(tail.double_length),
                break_length: length(tail.double_gap),
                ..DashStyle::default()
            };
        }
        symbol.border = Some(Box::new(if left == right {
            BorderStyle::SymmetricBorder { both: left }
        } else {
            BorderStyle::AsymmetricBorder { left, right }
        }));
    }

    fn border_color(&mut self, width: i16, color: u16) -> SymbolColor {
        if width > 0 {
            self.color(color)
        } else {
            SymbolColor::NoColor
        }
    }
}

/// Whether the main line draws something itself, so another line cannot
/// take its place.
fn draws_on_its_own(symbol: &LineSymbol) -> bool {
    (symbol.line_width.get() > 0. && symbol.color != SymbolColor::NoColor)
        || symbol
            .mid_symbol
            .as_ref()
            .is_some_and(|mid| !is_empty(&mid.symbol))
}

fn is_visible_double_line(tail: &LineTail) -> bool {
    tail.double_mode != LineTail::DOUBLE_OFF
        && (tail.double_width > 0 || tail.double_left_width > 0 || tail.double_right_width > 0)
}

/// `symbol` with Mapper's default placing of mid symbols, and the least number of
/// them `tail` gives: one more than the file says, so none for -1.
fn mid_symbol(symbol: PointSymbol, tail: &LineTail) -> MidSymbol {
    let minimum = match u16::try_from(tail.minimum_symbols) {
        Ok(more @ 1..) => more + 1,
        _ => 0,
    };
    MidSymbol {
        minimum_count: minimum,
        minimum_count_when_closed: minimum,
        show_at_least_one: tail.minimum_symbols >= 0,
        ..MidSymbol::new(symbol)
    }
}

impl Writer<'_> {
    /// One OCAD line symbol drawing `parts`.
    pub(super) fn line_symbol(
        &mut self,
        number: i32,
        common: &SymbolCommon,
        parts: LineParts<'_>,
    ) -> Result<usize> {
        let code = common.code;
        let mut bytes = self.start(number, symbol_type::LINE, common);
        let mut tail = LineTail::default();
        let lines = [parts.main, parts.framing, parts.double];
        if lines
            .iter()
            .flatten()
            .any(|line| line.minimum_length.get() > 0.)
        {
            self.warnings.map(Issue::MinimumSize);
        }
        // The main line, or else the double line, carries the line's point
        // symbols and offsets.
        let carrier = parts.main.or(parts.double);
        let others = [parts.framing, parts.main.and(parts.double)];
        if others.iter().flatten().any(|line| {
            line.start_offset.get() > 0. || line.end_offset.get() > 0. || line.shrinking.is_some()
        }) {
            self.warnings.symbol(code, Issue::OffsetsBesideMainLine);
        }
        if let Some(main) = parts.main {
            if let Some(color) = self.color(&mut bytes, main.color) {
                tail.line_color = color;
                tail.line_width = bytes.units_u16(main.line_width.get());
            }
            let style = line_style(&LINE_STYLES, main.cap_style, main.join_style);
            tail.line_style = style.unwrap_or_else(|| {
                self.warnings.symbol(code, Issue::LineCapsAndJoins);
                BEVEL_FLAT
            });
            self.dash_pattern(&mut bytes, main, &mut tail);
        } else if let Some(double) = parts.double
            && !double.is_dashed
        {
            tail.main_length = bytes.units_i16(double.segment_length.get());
            tail.end_length = bytes.units_i16(double.end_length.get());
        }
        if let Some(carrier) = carrier {
            tail.distance_from_start = bytes.units_i16(carrier.start_offset.get());
            tail.distance_to_end = bytes.units_i16(carrier.end_offset.get());
            if let Some(shrinking) = carrier.shrinking {
                tail.decrease_mode = match shrinking.towards {
                    ShrinkTowards::End => LineTail::DECREASE_TO_END,
                    ShrinkTowards::BothEnds => LineTail::DECREASE_TO_BOTH_ENDS,
                    ShrinkTowards::Start => LineTail::DECREASE_TO_START,
                };
                tail.decrease_symbol_size = bytes.fit_i16(shrinking.last_size.get() * 100.);
                tail.decrease_distance = u8::from(shrinking.shrinks_distance);
                tail.decrease_width = u8::from(shrinking.shrinks_width);
            }
        }
        if let Some(framing) = parts.framing
            && let Some(color) = self.color(&mut bytes, framing.color)
        {
            tail.framing_color = color;
            tail.framing_width = bytes.units_i16(framing.line_width.get());
            let style = line_style(PLAIN_LINE_STYLES, framing.cap_style, framing.join_style);
            tail.framing_style = style.unwrap_or_else(|| {
                self.warnings.symbol(code, Issue::FramingCapsAndJoins);
                BEVEL_FLAT
            });
        }
        if let Some(double) = parts.double {
            self.double_line(&mut bytes, double, &mut tail);
        }
        let elements = match carrier {
            Some(carrier) => self.line_point_symbols(&mut bytes, carrier, &mut tail)?,
            None => Default::default(),
        };
        bytes.append(&tail)?;
        bytes.append(&elements)?;
        // As OCAD and Mapper reckon it: the widest of the lines, a double
        // line with its borders, or the point symbols.
        let double = [
            tail.double_width,
            tail.double_left_width,
            tail.double_right_width,
        ]
        .into_iter()
        .map(|width| i32::from(width.max(0)))
        .sum::<i32>();
        let width = [
            i32::from(tail.line_width),
            i32::from(tail.framing_width.max(0)),
            double,
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        let extent = (width / 2).max(extent(elements.iter().flatten()));
        self.finish(bytes, extent, Picture::line(&tail, &elements))
    }

    /// The dash pattern of the main line.
    fn dash_pattern(&mut self, bytes: &mut SymbolBytes, main: &LineSymbol, tail: &mut LineTail) {
        let code = bytes.code;
        let dashes = &main.dash_style;
        let centered_in_dashes = main.mid_symbol.as_ref().is_some_and(|mid| {
            !is_empty(&mid.symbol) && mid.placement != MidSymbolPlacement::CenterOfGap
        });
        if !main.is_dashed {
            tail.main_length = bytes.units_i16(main.segment_length.get());
            tail.end_length = bytes.units_i16(main.end_length.get());
        } else if dashes.dashes_in_group > 1 {
            if dashes.dashes_in_group != 2 {
                self.warnings.symbol(code, Issue::DashGroupSize);
            }
            if centered_in_dashes {
                self.warnings.symbol(code, Issue::MidSymbolsOnDashGroups);
            }
            let in_group_break = dashes.in_group_break_length.get();
            tail.main_length = bytes.units_i16(2. * dashes.dash_length.get() + in_group_break);
            tail.main_gap = bytes.units_i16(dashes.break_length.get());
            tail.secondary_gap = bytes.units_i16(in_group_break);
            (tail.end_length, tail.end_gap) = match dashes.outer_dashes {
                OuterDashes::Full | OuterDashes::Half => (tail.main_length, tail.secondary_gap),
                OuterDashes::Custom {
                    length,
                    break_length,
                } => (
                    bytes.units_i16(length.get()),
                    bytes.units_i16(break_length.get()),
                ),
            };
        } else {
            if centered_in_dashes {
                // Only a secondary gap, as Mapper writes a dashed line with mid
                // symbols: they are centered in the dashes then.
                let dash_length = dashes.dash_length.get();
                tail.main_length = bytes.units_i16(dash_length + dashes.break_length.get());
                tail.end_length = match dashes.outer_dashes {
                    OuterDashes::Full => tail.main_length / 2,
                    OuterDashes::Custom {
                        length,
                        break_length,
                    } if break_length.get() == 0. && 2. * length.get() > dash_length => {
                        bytes.units_i16(length.get() - dash_length / 2.)
                    }
                    OuterDashes::Half | OuterDashes::Custom { .. } => {
                        self.warnings.symbol(code, Issue::OuterDashesWithMidSymbols);
                        tail.main_length / 2
                    }
                };
                tail.secondary_gap = bytes.units_i16(dashes.break_length.get());
            } else {
                tail.main_length = bytes.units_i16(dashes.dash_length.get());
                (tail.end_length, tail.end_gap) = match dashes.outer_dashes {
                    OuterDashes::Full => (tail.main_length, 0),
                    OuterDashes::Half => (tail.main_length / 2, 0),
                    OuterDashes::Custom {
                        length,
                        break_length,
                    } => (
                        bytes.units_i16(length.get()),
                        bytes.units_i16(break_length.get()),
                    ),
                };
                tail.main_gap = bytes.units_i16(dashes.break_length.get());
            }
        }
    }

    /// The double line's filling and borders.
    fn double_line(&mut self, bytes: &mut SymbolBytes, double: &LineSymbol, tail: &mut LineTail) {
        let code = bytes.code;
        let (left, right) = match double.border.as_deref() {
            Some(BorderStyle::SymmetricBorder { both }) => (both, both),
            Some(BorderStyle::AsymmetricBorder { left, right }) => (left, right),
            None => return,
        };
        if !matches!(double.cap_style, CapStyle::Flat)
            || !matches!(double.join_style, JoinStyle::Miter)
        {
            self.warnings.symbol(code, Issue::BorderedLineCapsAndJoins);
        }
        tail.double_width = bytes.units_i16(double.line_width.get());
        if let Some(color) = self.color(bytes, double.color) {
            tail.double_flags |= LineTail::DOUBLE_FILL_ON;
            tail.double_fill_color = color;
        }
        // The dashes of the line itself, which its borders follow.
        let line_dash = self.double_line_dash(bytes, double);
        let mut border = |border: &LineSymbolBorder| {
            let dash = border.dashed.as_ref();
            let dash = dash.map(|dash| DashUnits::of(bytes, dash));
            let color = self.color(bytes, border.color);
            match color.map(|color| (color, bytes.units_i16(border.width.get()))) {
                Some((color, width)) if width > 0 => {
                    if (border.shift.get() - border.width.get() / 2.).abs() > 0.005 {
                        self.warnings.symbol(code, Issue::BorderShift);
                    }
                    WrittenBorder {
                        color,
                        width,
                        dash: dash.or(line_dash),
                    }
                }
                _ => WrittenBorder {
                    color: 0,
                    width: 0,
                    dash,
                },
            }
        };
        let (left, right) = (border(left), border(right));
        (tail.double_left_color, tail.double_left_width) = (left.color, left.width);
        (tail.double_right_color, tail.double_right_width) = (right.color, right.width);

        let fill_dash = line_dash.filter(|_| tail.double_flags & LineTail::DOUBLE_FILL_ON != 0);
        tail.double_mode = match (left.dash, right.dash) {
            _ if fill_dash.is_some() => LineTail::DOUBLE_ALL_DASHED,
            (None, None) => LineTail::DOUBLE_CONTINUOUS,
            (Some(_), None) => LineTail::DOUBLE_LEFT_DASHED,
            (Some(_), Some(_)) => LineTail::DOUBLE_BORDERS_DASHED,
            (None, Some(_)) => {
                self.warnings.symbol(code, Issue::DashedRightBorder);
                LineTail::DOUBLE_BORDERS_DASHED
            }
        };
        // One pattern for all: that of the first border drawn, if any.
        let drawn: Vec<DashUnits> = [&left, &right]
            .into_iter()
            .filter(|border| border.width > 0)
            .filter_map(|border| border.dash)
            .chain(fill_dash)
            .collect();
        if drawn.iter().any(|dash| *dash != drawn[0]) {
            self.warnings.symbol(code, Issue::BorderDashesDiffer);
        }
        if let Some(dash) = drawn.first().copied().or(left.dash).or(right.dash) {
            tail.double_length = dash.length;
            tail.double_gap = dash.gap;
        }
    }

    /// The dashes of a line with borders itself, if it is dashed.
    fn double_line_dash(
        &mut self,
        bytes: &mut SymbolBytes,
        double: &LineSymbol,
    ) -> Option<DashUnits> {
        let code = bytes.code;
        if !double.is_dashed {
            return None;
        }
        let dashes = &double.dash_style;
        if dashes.dashes_in_group > 1 || dashes.outer_dashes != OuterDashes::Full {
            self.warnings.symbol(code, Issue::DashGroupsWithBorders);
        }
        if double
            .mid_symbol
            .as_ref()
            .is_some_and(|mid| !is_empty(&mid.symbol))
        {
            self.warnings.symbol(code, Issue::MidSymbolsWithBorders);
        }
        Some(DashUnits {
            length: bytes.units_i16(dashes.dash_length.get()),
            gap: bytes.units_i16(dashes.break_length.get()),
        })
    }

    /// The point symbols along, at the corners of and at the ends of
    /// `line`, in that order, with their data sizes set in `tail`.
    fn line_point_symbols(
        &mut self,
        bytes: &mut SymbolBytes,
        line: &LineSymbol,
        tail: &mut LineTail,
    ) -> Result<[Vec<Element>; 5]> {
        let code = bytes.code;
        let origin = geo_types::Coord::zero();
        let (primary, secondary) = self.mid_symbols(bytes, line, tail)?;
        let mut draw = |point: Option<&PointSymbol>| match point {
            Some(point) => self.elements(bytes, point, origin),
            None => Ok(Vec::new()),
        };
        let corner = draw(line.dash_symbol.as_deref())?;
        let start = draw(line.start_symbol.as_deref())?;
        let end = draw(line.end_symbol.as_deref())?;
        if !corner.is_empty() {
            // OCAD leaves out the corner symbol at the ends of a line that has
            // both a start and an end symbol, and only then.
            let suppressed = !start.is_empty() && !end.is_empty();
            if line.suppress_dash_symbol_at_ends != suppressed {
                self.warnings.symbol(
                    code,
                    if suppressed {
                        Issue::DashSymbolLeftOutAtEnds
                    } else {
                        Issue::DashSymbolDrawnAtEnds
                    },
                );
            }
            if !line.scale_dash_symbol {
                self.warnings.symbol(code, Issue::DashSymbolScaled);
            }
        }
        // OCAD 11 and later draw only the point symbols marked active, as
        // OCAD itself and Mapper mark every one that has elements.
        let off = line.switched_off.as_deref();
        let mut on_or_off = |on: Vec<Element>, flag, off: Option<&Option<PointSymbol>>| {
            let off = off.and_then(Option::as_ref);
            if on.is_empty() {
                return off.map_or(Ok(on), |off| self.elements(bytes, off, origin));
            }
            tail.active_symbols |= flag;
            if off.is_some() {
                self.warnings.symbol(code, Issue::ReplacedSwitchedOffSymbol);
            }
            Ok(on)
        };
        let elements = [
            primary,
            on_or_off(
                secondary,
                LineTail::USE_SECONDARY,
                off.map(|off| &off.second_mid),
            )?,
            on_or_off(corner, LineTail::USE_CORNER, off.map(|off| &off.dash))?,
            on_or_off(start, LineTail::USE_START, off.map(|off| &off.start))?,
            on_or_off(end, LineTail::USE_END, off.map(|off| &off.end))?,
        ];
        tail.primary_data_size = data_size(&elements[0])?;
        tail.secondary_data_size = data_size(&elements[1])?;
        tail.corner_data_size = data_size(&elements[2])?;
        tail.start_data_size = data_size(&elements[3])?;
        tail.end_data_size = data_size(&elements[4])?;
        Ok(elements)
    }

    /// The elements of the primary and the secondary symbol along `line`: its
    /// mid symbol and its second one, in the places that suit them.
    fn mid_symbols(
        &mut self,
        bytes: &mut SymbolBytes,
        line: &LineSymbol,
        tail: &mut LineTail,
    ) -> Result<(Vec<Element>, Vec<Element>)> {
        let code = bytes.code;
        let origin = geo_types::Coord::zero();
        let mut primary = Vec::new();
        let mut secondary = Vec::new();
        let Some(mid) = &line.mid_symbol else {
            return Ok((primary, secondary));
        };
        if !is_empty(&mid.symbol) {
            let minimum = mid.minimum_count.max(mid.minimum_count_when_closed);
            if mid.minimum_count != mid.minimum_count_when_closed {
                self.warnings.symbol(code, Issue::MidSymbolCountWhenClosed);
            }
            // One less than the least number: 0 for one, -1 for none.
            tail.minimum_symbols = if minimum > 0 {
                bytes.fit_i16(f64::from(minimum - 1))
            } else if mid.show_at_least_one {
                0
            } else {
                -1
            };
            let elements = self.elements(bytes, &mid.symbol, origin)?;
            let in_dash_groups = mid.placement == MidSymbolPlacement::CenterOfDashGroup;
            if in_dash_groups && !line.is_dashed && mid.symbols_per_spot <= 1 {
                secondary = elements;
            } else {
                tail.primary_symbol_count = bytes.fit_i16(mid.symbols_per_spot.into());
                tail.primary_symbol_distance = bytes.units_i16(mid.distance.get());
                primary = elements;
            }
        }
        if let Some(second) = &mid.second
            && !is_empty(second)
        {
            let elements = self.elements(bytes, second, origin)?;
            if secondary.is_empty() {
                secondary = elements;
            } else {
                // The two take turns, so they can trade places.
                primary = elements;
                tail.primary_symbol_count = 1;
            }
        }
        Ok((primary, secondary))
    }
}

/// The lengths of a dash and the gap after it, in file units.
#[derive(Clone, Copy, PartialEq, Eq)]
struct DashUnits {
    length: i16,
    gap: i16,
}

impl DashUnits {
    fn of(bytes: &mut SymbolBytes, dash: &BorderDash) -> Self {
        Self {
            length: bytes.units_i16(dash.dash_length.get()),
            gap: bytes.units_i16(dash.break_length.get()),
        }
    }
}

/// A border of a double line. One that draws nothing has no width.
struct WrittenBorder {
    color: u16,
    width: i16,
    dash: Option<DashUnits>,
}
