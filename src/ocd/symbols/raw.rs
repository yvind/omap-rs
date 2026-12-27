//! Symbol structures as the file lays them out.
//!
//! Every symbol starts with a [`BaseSymbol`]. The structure after it depends
//! on the symbol type; point symbol elements follow that.

use std::io::{Read, Seek};

use binrw::{BinRead as _, BinResult, binrw, binwrite};
use geo_types::Coord;

use crate::ocd::units::FileCoord;

/// The symbol type values.
pub(crate) mod symbol_type {
    pub(crate) const POINT: u8 = 1;
    pub(crate) const LINE: u8 = 2;
    pub(crate) const AREA: u8 = 3;
    pub(crate) const TEXT: u8 = 4;
    pub(crate) const LINE_TEXT: u8 = 6;
    pub(crate) const RECTANGLE: u8 = 7;
}

/// The part every symbol starts with.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone)]
pub(crate) struct BaseSymbol {
    /// The symbol's size in bytes, including what follows the base.
    pub size: i32,
    /// 1000 times the symbol number: 203.145 is 203145.
    pub number: i32,
    pub symbol_type: u8,
    pub flags: u8,
    pub selected: u8,
    pub status: u8,
    pub tool: u8,
    pub course_setting_mode: u8,
    pub course_setting_type: u8,
    pub control_description_flags: u8,
    pub extent: i32,
    pub file_position: u32,
    pub unused: [u8; 2],
    pub color_count: i16,
    pub colors: [u16; 14],
    /// The symbol's name, zero-terminated UTF-16.
    pub description: [u16; 64],
    /// 22 rows of 22 pixels from the bottom up, each a color of a fixed palette.
    pub icon: [u8; 484],
    pub groups: [u16; 64],
}

impl BaseSymbol {
    /// The base's size in the file.
    pub(crate) const SIZE: usize = 796;

    /// Flag: the symbol may be rotated.
    pub(crate) const ROTATABLE: u8 = 0x01;
    /// Status: the symbol is protected.
    pub(crate) const PROTECTED: u8 = 0x01;
    /// Status: the symbol is hidden.
    pub(crate) const HIDDEN: u8 = 0x02;

    /// A base for a symbol of `symbol_type` numbered `number`, all else
    /// zero.
    pub(crate) fn new(number: i32, symbol_type: u8) -> Self {
        Self {
            size: 0,
            number,
            symbol_type,
            flags: 0,
            selected: 0,
            status: 0,
            tool: 0,
            course_setting_mode: 0,
            course_setting_type: 0,
            control_description_flags: 0,
            extent: 0,
            file_position: 0,
            unused: [0; 2],
            color_count: 0,
            colors: [0; 14],
            description: [0; 64],
            icon: [0; 484],
            groups: [0; 64],
        }
    }

    /// The symbol's name.
    pub(crate) fn name(&self) -> String {
        let end = self
            .description
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(self.description.len());
        String::from_utf16_lossy(&self.description[..end])
    }
}

/// What follows the base of a point symbol.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(crate) struct PointTail {
    /// The size of the elements, in 8-byte units.
    pub data_size: u16,
    pub reserved: u16,
}

/// What follows the base of a line symbol.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(crate) struct LineTail {
    pub line_color: u16,
    pub line_width: u16,
    pub line_style: u16,
    pub distance_from_start: i16,
    pub distance_to_end: i16,
    pub main_length: i16,
    pub end_length: i16,
    pub main_gap: i16,
    pub secondary_gap: i16,
    pub end_gap: i16,
    pub minimum_symbols: i16,
    pub primary_symbol_count: i16,
    pub primary_symbol_distance: i16,
    pub double_mode: u16,
    pub double_flags: u16,
    pub double_fill_color: u16,
    pub double_left_color: u16,
    pub double_right_color: u16,
    pub double_width: i16,
    pub double_left_width: i16,
    pub double_right_width: i16,
    pub double_length: i16,
    pub double_gap: i16,
    pub double_background_color: u16,
    pub reserved_1: [u16; 2],
    /// Which way the symbols along the line get smaller: the `DECREASE_*` values.
    pub decrease_mode: u16,
    /// The size of the last symbol, in percent.
    pub decrease_symbol_size: i16,
    /// Whether the distance between the symbols gets smaller too. OCAD's
    /// documentation says that this disables it, but OCAD Viewer draws it so.
    pub decrease_distance: u8,
    /// Whether the lines the symbols are drawn with get thinner too.
    pub decrease_width: u8,
    pub framing_color: u16,
    pub framing_width: i16,
    pub framing_style: u16,
    pub primary_data_size: u16,
    pub secondary_data_size: u16,
    pub corner_data_size: u16,
    pub start_data_size: u16,
    pub end_data_size: u16,
    /// Which of the point symbols OCAD 11 and later draw: the `USE_*` bits.
    pub active_symbols: u8,
    pub reserved_3: u8,
}

impl LineTail {
    /// Double line mode: off.
    pub(crate) const DOUBLE_OFF: u16 = 0;
    /// Double line mode: continuous.
    pub(crate) const DOUBLE_CONTINUOUS: u16 = 1;
    /// Double line mode: the left border is dashed.
    pub(crate) const DOUBLE_LEFT_DASHED: u16 = 2;
    /// Double line mode: both borders are dashed.
    pub(crate) const DOUBLE_BORDERS_DASHED: u16 = 3;
    /// Double line mode: the borders and the filling are dashed.
    pub(crate) const DOUBLE_ALL_DASHED: u16 = 4;

    /// Decrease mode: towards the end.
    pub(crate) const DECREASE_TO_END: u16 = 1;
    /// Decrease mode: towards both ends.
    pub(crate) const DECREASE_TO_BOTH_ENDS: u16 = 2;
    /// Decrease mode: towards the first symbol.
    pub(crate) const DECREASE_TO_START: u16 = 3;

    /// Active symbol: the end symbol is drawn.
    pub(crate) const USE_END: u8 = 0x01;
    /// Active symbol: the start symbol is drawn.
    pub(crate) const USE_START: u8 = 0x02;
    /// Active symbol: the corner symbol is drawn.
    pub(crate) const USE_CORNER: u8 = 0x04;
    /// Active symbol: the secondary symbol is drawn.
    pub(crate) const USE_SECONDARY: u8 = 0x08;

    /// Double line flag: the filling has a color.
    pub(crate) const DOUBLE_FILL_ON: u16 = 0x01;
    /// Double line flag: the background color is on.
    pub(crate) const DOUBLE_BACKGROUND_ON: u16 = 0x02;
}

/// What follows the base of an area symbol.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(crate) struct AreaTail {
    /// The number of the line symbol that draws the border.
    pub border_symbol: i32,
    pub fill_color: u16,
    pub hatch_mode: u16,
    pub hatch_color: u16,
    pub hatch_line_width: u16,
    pub hatch_distance: u16,
    pub hatch_angle_1: i16,
    pub hatch_angle_2: i16,
    pub fill_on: u8,
    pub border_on: u8,
    pub structure_mode: u8,
    pub structure_draw: u8,
    pub structure_width: u16,
    pub structure_height: u16,
    pub structure_angle: i16,
    pub structure_variation_x: u8,
    pub structure_variation_y: u8,
    pub structure_minimum_distance: u16,
    pub reserved: u16,
    /// The size of the structure's elements, in 8-byte units.
    pub data_size: u16,
}

impl AreaTail {
    /// Hatch mode: no hatching.
    pub(crate) const HATCH_NONE: u16 = 0;
    /// Hatch mode: one set of lines.
    pub(crate) const HATCH_SINGLE: u16 = 1;
    /// Hatch mode: two sets of lines.
    pub(crate) const HATCH_CROSS: u16 = 2;
    /// Structure mode: no structure.
    pub(crate) const STRUCTURE_NONE: u8 = 0;
    /// Structure mode: aligned rows.
    pub(crate) const STRUCTURE_ALIGNED: u8 = 1;
    /// Structure mode: every other row shifted by half the width.
    pub(crate) const STRUCTURE_SHIFTED: u8 = 2;
}

/// The longest start of `text` of whole characters that fits `bytes`.
fn prefix(text: &str, bytes: usize) -> &str {
    let mut length = text.len().min(bytes);
    while !text.is_char_boundary(length) {
        length -= 1;
    }
    &text[..length]
}

/// A Pascal string of up to `N` bytes, UTF-8 in this version.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone)]
pub(crate) struct PascalString<const N: usize> {
    pub length: u8,
    pub data: [u8; N],
}

impl<const N: usize> Default for PascalString<N> {
    fn default() -> Self {
        Self {
            length: 0,
            data: [0; N],
        }
    }
}

impl<const N: usize> PascalString<N> {
    pub(crate) fn text(&self) -> String {
        let length = usize::from(self.length).min(N);
        String::from_utf8_lossy(&self.data[..length]).into_owned()
    }

    /// `text`, cut to the longest prefix of whole characters that fits.
    pub(crate) fn new(text: &str) -> Self {
        let text = prefix(text, N);
        let mut data = [0; N];
        data[..text.len()].copy_from_slice(text.as_bytes());
        Self {
            // At most 31.
            length: text.len() as u8,
            data,
        }
    }
}

/// Font, color, size, weight, spacing and alignment of text.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(crate) struct BasicText {
    pub font_name: PascalString<31>,
    pub color: u16,
    /// Tenths of a point.
    pub font_size: u16,
    /// 400 normal, 700 bold.
    pub weight: u16,
    pub italic: u8,
    pub charset: u8,
    /// Percent.
    pub character_spacing: i16,
    /// Percent.
    pub word_spacing: u16,
    pub alignment: u16,
}

impl BasicText {
    pub(crate) const HORIZONTAL_MASK: u16 = 0x03;
    pub(crate) const LEFT: u16 = 0x00;
    pub(crate) const CENTER: u16 = 0x01;
    pub(crate) const RIGHT: u16 = 0x02;
    pub(crate) const JUSTIFIED: u16 = 0x03;
    pub(crate) const VERTICAL_MASK: u16 = 0x0c;
    pub(crate) const BOTTOM: u16 = 0x00;
    pub(crate) const MIDDLE: u16 = 0x04;
    pub(crate) const TOP: u16 = 0x08;
}

/// How text is framed.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(crate) struct Framing {
    pub mode: u8,
    pub line_style: u8,
    pub point_symbol_on: u8,
    pub point_symbol_number: u32,
    pub reserved: [u8; 19],
    pub border_left: u16,
    pub border_bottom: u16,
    pub border_right: u16,
    pub border_top: u16,
    pub color: u16,
    pub line_width: u16,
    pub font_weight: u16,
    pub italic: u16,
    pub offset_x: i16,
    pub offset_y: i16,
}

impl Framing {
    pub(crate) const NONE: u8 = 0;
    pub(crate) const SHADOW: u8 = 1;
    pub(crate) const LINE: u8 = 2;
    pub(crate) const RECTANGLE: u8 = 3;
    /// Framing line style: round joins.
    pub(crate) const ROUND: u8 = 1;
    /// Framing line style: bevel joins.
    pub(crate) const BEVEL: u8 = 2;
    /// Framing line style: miter joins.
    pub(crate) const MITER: u8 = 4;
}

/// What follows the base of a text symbol.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(crate) struct TextTail {
    pub basic: BasicText,
    /// Percent of the font size.
    pub line_spacing: u16,
    pub paragraph_spacing: i16,
    pub indent_first_line: u16,
    pub indent_other_lines: u16,
    pub tab_count: u16,
    pub tabs: [i32; 32],
    pub line_below_on: u16,
    pub line_below_color: u16,
    pub line_below_width: u16,
    pub line_below_offset: u16,
    pub reserved: u16,
    pub framing: Framing,
}

/// What follows the base of a line text symbol.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(crate) struct LineTextTail {
    pub basic: BasicText,
    pub framing: Framing,
}

/// What follows the base of a rectangle symbol.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default)]
pub(crate) struct RectangleTail {
    pub line_color: u16,
    pub line_width: u16,
    pub corner_radius: u16,
    pub grid_flags: u16,
    pub cell_width: u16,
    pub cell_height: u16,
    pub reserved_1: [u16; 2],
    pub unnumbered_cells: u16,
    pub unnumbered_text: PascalString<3>,
    pub line_style: u16,
    pub reserved_2: [u8; 32],
    pub reserved_3: u16,
    /// Tenths of a point, as in text symbols.
    pub font_size: u16,
    pub reserved_4: [u16; 4],
}

impl RectangleTail {
    /// Grid flag: the rectangle has a grid.
    pub(crate) const GRID_ON: u16 = 0x01;
    /// Grid flag: the cells are numbered. The documentation says from the
    /// bottom, but OCAD Viewer starts at the top.
    pub(crate) const NUMBERED: u16 = 0x02;
    /// Grid flag: the numbers start at the bottom. Not documented, but OCAD
    /// Viewer draws it so.
    pub(crate) const FROM_BOTTOM: u16 = 0x04;

    /// Line style: round caps, so round joins.
    pub(crate) const ROUND: u16 = 0;
    /// Line style: flat caps. Taken to join with a bevel, as in line symbols.
    pub(crate) const BEVEL: u16 = 1;
    /// Line style: flat caps. Taken to join with a miter, as in line symbols.
    pub(crate) const MITER: u16 = 4;
}

/// A point symbol element's header; its coordinates follow it.
#[binrw]
#[brw(little)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ElementHeader {
    pub element_type: u16,
    pub flags: u16,
    pub color: u16,
    pub line_width: i16,
    pub diameter: i16,
    pub coord_count: u16,
    pub reserved: [u8; 4],
}

impl ElementHeader {
    pub(crate) const LINE: u16 = 1;
    pub(crate) const AREA: u16 = 2;
    pub(crate) const CIRCLE: u16 = 3;
    pub(crate) const DOT: u16 = 4;
}

/// A point symbol element: a dot, circle, line or area of one color.
#[binwrite]
#[brw(little)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Element {
    pub header: ElementHeader,
    pub coords: Vec<FileCoord>,
}

impl Element {
    /// Where a dot or circle is.
    pub(crate) fn position(&self) -> Coord {
        self.coords
            .first()
            .map_or_else(Coord::zero, |at| at.coord())
    }
}

/// Read elements taking up `data_size` 8-byte units.
pub(crate) fn read_elements<R: Read + Seek>(
    reader: &mut R,
    data_size: u16,
) -> BinResult<Vec<Element>> {
    let mut elements = Vec::new();
    let mut remaining = usize::from(data_size);
    while remaining >= 2 {
        let header = ElementHeader::read_le(reader)?;
        let count = usize::from(header.coord_count).min(remaining - 2);
        let coords = (0..count)
            .map(|_| FileCoord::read_le(reader))
            .collect::<BinResult<Vec<_>>>()?;
        remaining -= 2 + count;
        elements.push(Element { header, coords });
    }
    // Skip whatever a damaged size leaves over.
    reader.seek(std::io::SeekFrom::Current(
        i64::try_from(remaining * 8).unwrap_or(0),
    ))?;
    Ok(elements)
}
