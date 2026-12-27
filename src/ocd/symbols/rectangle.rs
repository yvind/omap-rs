//! Rectangle symbols: an outline and a grid of numbered cells.

use std::io::Cursor;

use binrw::BinRead as _;

use super::Reader;
use super::icon::Picture;
use super::raw::{PascalString, RectangleLineStyle, RectangleTail, SymbolType};
use super::text::{MM_PER_POINT, tenths_of_point};
use super::write::Writer;
use crate::NonNegativeF64;
use crate::ocd::Result;
use crate::ocd::units::length;
use crate::symbols::{GridNumbering, JoinStyle, RectangleGrid, RectangleSymbol, SymbolCommon};
use crate::warning::Issue;

impl Reader<'_> {
    pub(super) fn rectangle_symbol(
        &mut self,
        common: SymbolCommon,
        cursor: &mut Cursor<&[u8]>,
    ) -> Result<RectangleSymbol> {
        let tail = RectangleTail::read_le(cursor)?;
        let code = common.code;
        let mut symbol = RectangleSymbol::new(code, "");
        symbol.common = common;
        symbol.line_width = length(tail.line_width);
        if tail.line_width > 0 {
            symbol.color = self.color(tail.line_color);
        }
        symbol.corner_radius = length(tail.corner_radius);
        symbol.join_style = match tail.line_style {
            RectangleLineStyle::Round => JoinStyle::Round,
            RectangleLineStyle::Bevel => JoinStyle::Bevel,
            RectangleLineStyle::Miter => JoinStyle::Miter,
            RectangleLineStyle::Unknown(_) => {
                self.warnings.symbol(code, Issue::UnknownRectangleJoin);
                JoinStyle::Round
            }
        };
        let has = |flag| tail.grid_flags & flag != 0;
        if has(RectangleTail::GRID_ON) {
            symbol.grid = Some(RectangleGrid {
                cell_width: length(tail.cell_width),
                cell_height: length(tail.cell_height),
                numbering: has(RectangleTail::NUMBERED).then(|| GridNumbering {
                    from_bottom: has(RectangleTail::FROM_BOTTOM),
                    unnumbered_cells: tail.unnumbered_cells,
                    unnumbered_text: tail.unnumbered_text.text(),
                    font_size: NonNegativeF64::clamped_from(
                        f64::from(tail.font_size) / 10. * MM_PER_POINT,
                    ),
                }),
            });
        }
        Ok(symbol)
    }
}

impl Writer<'_> {
    pub(super) fn rectangle_symbol(
        &mut self,
        number: i32,
        common: &SymbolCommon,
        rectangle: &RectangleSymbol,
    ) -> Result<usize> {
        let mut bytes = self.start(number, SymbolType::Rectangle, common);
        let mut tail = RectangleTail {
            corner_radius: bytes.units_u16(rectangle.corner_radius.get()),
            line_style: match rectangle.join_style {
                JoinStyle::Round => RectangleLineStyle::Round,
                JoinStyle::Bevel => RectangleLineStyle::Bevel,
                JoinStyle::Miter => RectangleLineStyle::Miter,
            },
            ..RectangleTail::default()
        };
        if let Some(color) = self.color(&mut bytes, rectangle.color) {
            tail.line_color = color;
            tail.line_width = bytes.units_u16(rectangle.line_width.get());
        }
        if let Some(grid) = &rectangle.grid {
            tail.grid_flags = RectangleTail::GRID_ON;
            tail.cell_width = bytes.units_u16(grid.cell_width.get());
            tail.cell_height = bytes.units_u16(grid.cell_height.get());
            if let Some(numbering) = &grid.numbering {
                tail.grid_flags |= RectangleTail::NUMBERED;
                if numbering.from_bottom {
                    tail.grid_flags |= RectangleTail::FROM_BOTTOM;
                }
                tail.unnumbered_cells = numbering.unnumbered_cells;
                tail.unnumbered_text = PascalString::new(&numbering.unnumbered_text);
                if tail.unnumbered_text.text() != numbering.unnumbered_text {
                    self.warnings.symbol(common.code, Issue::LongUnnumberedText);
                }
                tail.font_size = bytes.fit_u16(tenths_of_point(numbering.font_size));
            }
        }
        bytes.append(&tail)?;
        self.finish(
            bytes,
            i32::from(tail.line_width / 2),
            Picture::rectangle(&tail),
        )
    }
}
