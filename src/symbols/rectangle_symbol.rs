use super::{JoinStyle, SymbolCommon};
use crate::{
    Code, NonNegativeF64,
    colors::{ColorId, SymbolColor},
};

/// Cells drawn in a rectangle.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RectangleGrid {
    /// The width of a cell in mm.
    pub cell_width: NonNegativeF64,
    /// The height of a cell in mm.
    pub cell_height: NonNegativeF64,
    /// The numbers in the cells, if they have any.
    pub numbering: Option<GridNumbering>,
}

/// The numbers in the cells of a grid, from left to right and row by row.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GridNumbering {
    /// Whether they start in the bottom row, instead of the top one.
    pub from_bottom: bool,
    /// How many cells at the end have no number.
    pub unnumbered_cells: u16,
    /// What is written in those instead.
    pub unnumbered_text: String,
    /// The font size in mm.
    pub font_size: NonNegativeF64,
}

/// A symbol for rectangles, such as a frame or the grid of a control
/// description. Only OCAD has it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RectangleSymbol {
    /// Common symbol properties.
    pub common: SymbolCommon,
    /// The color of the lines.
    pub color: SymbolColor,
    /// The width of the lines in mm.
    pub line_width: NonNegativeF64,
    /// How the lines join at the corners.
    pub join_style: JoinStyle,
    /// The radius the corners are rounded with in mm.
    pub corner_radius: NonNegativeF64,
    /// The grid in the rectangle, if it has one.
    pub grid: Option<RectangleGrid>,
}

impl RectangleSymbol {
    /// Create a new empty rectangle symbol with the given code and name.
    pub fn new(code: Code, name: impl Into<String>) -> Self {
        Self {
            common: SymbolCommon {
                code,
                name: name.into(),
                ..Default::default()
            },
            color: SymbolColor::NoColor,
            line_width: NonNegativeF64::default(),
            join_style: JoinStyle::default(),
            corner_radius: NonNegativeF64::default(),
            grid: None,
        }
    }

    /// Every color used in this symbol definition.
    pub fn colors(&self) -> Vec<ColorId> {
        crate::references::own_colors(self)
    }
}
