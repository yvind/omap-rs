use super::{PointSymbol, SymbolCommon};
#[cfg(feature = "serde")]
use crate::utils::is_default;
use crate::{
    Code, NonNegativeF64,
    colors::{ColorId, SymbolColor},
};

/// A line symbol definition.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LineSymbol {
    /// Common symbol properties.
    pub common: SymbolCommon,

    /// Optional border styling.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub border: Option<Box<BorderStyle>>,

    /// Optional point symbol placed at the start of the line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub start_symbol: Option<Box<PointSymbol>>,
    /// Optional point symbols placed repeatedly along the line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub mid_symbol: Option<Box<MidSymbol>>,
    /// Optional point symbol placed at the end of the line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub end_symbol: Option<Box<PointSymbol>>,
    /// Optional point symbol placed on the dash points of the line's objects, also if
    /// the line is not dashed.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub dash_symbol: Option<Box<DashSymbol>>,

    /// How the point symbols along the line get smaller, if they do.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub shrinking: Option<Shrinking>,

    /// The line colour.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub color: SymbolColor,
    /// The line width in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub line_width: NonNegativeF64,
    /// Minimum allowed length in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub minimum_length: NonNegativeF64,
    /// Offset applied at the start of the line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub start_offset: NonNegativeF64,
    /// Offset applied at the end of the line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub end_offset: NonNegativeF64,

    /// Whether the line is dashed.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub is_dashed: bool,
    /// The dashes. Has no effect on a line that is not dashed.
    pub dash_style: DashStyle,
    /// The distance between mid symbols in mm. Has no effect on a dashed line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub segment_length: NonNegativeF64,
    /// The distance from the line ends to the first and last mid symbol in mm.
    /// Has no effect on a dashed line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub end_length: NonNegativeF64,
    /// The cap style for line ends.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub cap_style: CapStyle,
    /// The join style at line vertices.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub join_style: JoinStyle,
}

impl LineSymbol {
    /// Create a new empty line symbol with the given code and name.
    pub fn new(code: Code, name: impl Into<String>) -> Self {
        let common = SymbolCommon {
            code,
            name: name.into(),
            ..Default::default()
        };
        Self {
            common,
            border: None,
            start_symbol: None,
            mid_symbol: None,
            end_symbol: None,
            dash_symbol: None,
            shrinking: None,
            color: SymbolColor::NoColor,
            line_width: NonNegativeF64::default(),
            minimum_length: NonNegativeF64::default(),
            start_offset: NonNegativeF64::default(),
            end_offset: NonNegativeF64::default(),
            is_dashed: false,
            dash_style: DashStyle::default(),
            segment_length: NonNegativeF64::clamped_from(4.),
            end_length: NonNegativeF64::default(),
            cap_style: CapStyle::default(),
            join_style: JoinStyle::default(),
        }
    }

    /// Get the display name of this line symbol.
    pub fn name(&self) -> &str {
        &self.common.name
    }

    /// Set the line color (builder-style).
    pub fn with_color(mut self, color: SymbolColor) -> Self {
        self.color = color;
        self
    }

    /// Set the line width in mm (builder-style).
    pub fn with_line_width(mut self, width: NonNegativeF64) -> Self {
        self.line_width = width;
        self
    }

    /// Set the start symbol (builder-style).
    pub fn with_start_symbol(mut self, symbol: PointSymbol) -> Self {
        self.start_symbol = Some(Box::new(symbol));
        self
    }

    /// Set the mid symbol (builder-style).
    pub fn with_mid_symbol(mut self, symbol: MidSymbol) -> Self {
        self.mid_symbol = Some(Box::new(symbol));
        self
    }

    /// Set the end symbol (builder-style).
    pub fn with_end_symbol(mut self, symbol: PointSymbol) -> Self {
        self.end_symbol = Some(Box::new(symbol));
        self
    }

    /// Set the dash symbol (builder-style).
    pub fn with_dash_symbol(mut self, symbol: DashSymbol) -> Self {
        self.dash_symbol = Some(Box::new(symbol));
        self
    }

    /// Set the border style (builder-style).
    pub fn with_border(mut self, border: BorderStyle) -> Self {
        self.border = Some(Box::new(border));
        self
    }

    /// Set the cap style (builder-style).
    pub fn with_cap_style(mut self, cap: CapStyle) -> Self {
        self.cap_style = cap;
        self
    }

    /// Set the join style (builder-style).
    pub fn with_join_style(mut self, join: JoinStyle) -> Self {
        self.join_style = join;
        self
    }

    /// Make the line dashed (builder-style).
    pub fn with_dash_style(mut self, dash: DashStyle) -> Self {
        self.is_dashed = true;
        self.dash_style = dash;
        self
    }

    /// Mark as a helper symbol (builder-style).
    pub fn as_helper_symbol(mut self) -> Self {
        self.common.is_helper_symbol = true;
        self
    }

    /// Every color used in this symbol definition, its borders' and point
    /// symbols' included.
    pub fn colors(&self) -> Vec<ColorId> {
        crate::references::own_colors(self)
    }
}

/// Where the point symbols along a line get smaller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ShrinkTowards {
    /// From the start to the end.
    End,
    /// From the middle to both ends.
    BothEnds,
    /// From the end to the start.
    Start,
}

/// How the mid symbols of a line get smaller along it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Shrinking {
    /// Where they are smallest.
    pub towards: ShrinkTowards,
    /// The size of the smallest, as a share of their full size.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub last_size: NonNegativeF64,
    /// Whether the distance between them gets smaller too.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub shrinks_distance: bool,
    /// Whether the lines the symbols are drawn with get thinner too.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub shrinks_width: bool,
}

/// Point symbols placed repeatedly along a line, and how.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MidSymbol {
    /// The symbol to place.
    pub symbol: PointSymbol,
    /// Optional symbol halfway between each two spots with the first.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub second: Option<PointSymbol>,
    /// Number of mid symbols per placement spot.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub symbols_per_spot: u16,
    /// Distance in mm between the symbols at a spot.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub distance: NonNegativeF64,
    /// Min number of mid symbols
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub minimum_count: u16,
    /// Min number of mid symbols if the line is closed
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub minimum_count_when_closed: u16,
    /// Whether to always show at least 1 mid symbol
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub show_at_least_one: bool,
    /// Where on a dashed line to place the mid symbols
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub placement: MidSymbolPlacement,
}

impl MidSymbol {
    /// One `symbol` at each spot, and at least one on the line.
    pub fn new(symbol: PointSymbol) -> Self {
        Self {
            symbol,
            second: None,
            symbols_per_spot: 1,
            distance: NonNegativeF64::default(),
            minimum_count: 0,
            minimum_count_when_closed: 0,
            show_at_least_one: true,
            placement: MidSymbolPlacement::default(),
        }
    }
}

/// A point symbol placed on dash points, and how.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DashSymbol {
    /// The symbol to place.
    pub symbol: PointSymbol,
    /// Whether to leave it out at the line ends.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub suppress_at_ends: bool,
    /// Whether it is scaled at corners.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub scale_at_corners: bool,
}

impl DashSymbol {
    /// `symbol` at every dash point, scaled at corners.
    pub fn new(symbol: PointSymbol) -> Self {
        Self {
            symbol,
            suppress_at_ends: false,
            scale_at_corners: true,
        }
    }
}

/// Cap style for line endpoints.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CapStyle {
    /// Flat cap (no extension beyond endpoint).
    #[default]
    Flat = 0,
    /// Round cap (semi-circular extension).
    Round = 1,
    /// Square cap (rectangular extension).
    Square = 2,
    /// Pointed cap (tapered extension).
    Pointed = 3,
}

/// Join style at line vertices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum JoinStyle {
    /// Bevel join.
    Bevel = 0,
    /// Miter join.
    #[default]
    Miter = 1,
    /// Round join.
    Round = 2,
}

/// Placement of mid symbols relative to the line's dash pattern.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MidSymbolPlacement {
    /// Mid symbols on every dash
    #[default]
    CenterOfDash = 0,
    /// Mid symbols on the center of a dash group
    CenterOfDashGroup = 1,
    /// Mid symbols on the main gap (i.e. not between dashes in a group)
    CenterOfGap = 2,
}

/// Whether the border is symmetric (same on both sides) or asymmetric.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BorderStyle {
    /// Both sides share the same border definition.
    SymmetricBorder {
        /// The shared border.
        both: LineSymbolBorder,
    },
    /// Left and right borders have different definitions.
    AsymmetricBorder {
        /// The left border.
        left: LineSymbolBorder,
        /// The right border.
        right: LineSymbolBorder,
    },
}

/// A single border line definition alongside the main line.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LineSymbolBorder {
    /// Border colour.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub color: SymbolColor,
    /// Border width in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub width: NonNegativeF64,
    /// Shift from the main line in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub shift: NonNegativeF64,
    /// Optional dashed pattern for the border.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub dashed: Option<BorderDash>,
}

/// Dash parameters for a border line.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BorderDash {
    /// Length of each dash in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub dash_length: NonNegativeF64,
    /// Length of the gap between dashes in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub break_length: NonNegativeF64,
}

/// The dashes of a dashed line.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DashStyle {
    /// Length of each dash in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub dash_length: NonNegativeF64,
    /// Length of the gap between dashes, or groups of dashes, in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub break_length: NonNegativeF64,
    /// How many dashes to group together. Mapper allows up to 4.
    pub dashes_in_group: u8,
    /// Length of the gap between dashes within a group in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub in_group_break_length: NonNegativeF64,
    /// The first and last dashes of a line, or groups of dashes.
    pub outer_dashes: OuterDashes,
}

/// How long the first and last dashes of a line are, or groups of dashes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum OuterDashes {
    /// As long as the others.
    #[default]
    Full,
    /// Half as long as the others. Has no effect on grouped dashes.
    Half,
    /// Of a length of their own.
    Custom {
        /// Length of the dash, or of the group with the gap in it, in mm.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        length: NonNegativeF64,
        /// Length of the gap in the middle of it in mm, or 0 for a single dash.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        break_length: NonNegativeF64,
    },
}

/// Mapper's defaults: single dashes of 4 mm with 1 mm between.
impl Default for DashStyle {
    fn default() -> Self {
        Self {
            dash_length: NonNegativeF64::clamped_from(4.),
            break_length: NonNegativeF64::one(),
            dashes_in_group: 1,
            in_group_break_length: NonNegativeF64::clamped_from(0.5),
            outer_dashes: OuterDashes::Full,
        }
    }
}
