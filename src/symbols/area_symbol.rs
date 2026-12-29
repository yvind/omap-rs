use super::{PointSymbol, SymbolCommon};
#[cfg(feature = "serde")]
use crate::utils::is_default;
use crate::{
    Code, NonNegativeF64, UnitF64,
    colors::{ColorId, SymbolColor},
};

/// A fill pattern applied to an area: parallel lines, or rows of points.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FillPattern {
    /// Rotation angle of the pattern.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub angle: f64,
    /// Spacing between adjacent lines or rows.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub line_spacing: NonNegativeF64,
    /// Perpendicular offset of the lines or rows.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub line_offset: NonNegativeF64,
    /// Whether the pattern may be rotated with an object.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub rotatable: bool,
    /// What the pattern is made of.
    pub kind: PatternKind,
}

/// What a [`FillPattern`] is made of.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PatternKind {
    /// Parallel lines.
    Lines {
        /// Color of the lines.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        color: SymbolColor,
        /// Width of the lines.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        width: NonNegativeF64,
    },
    /// Rows of points.
    Points {
        /// Point symbol repeated by the pattern.
        point: PointSymbol,
        /// Spacing between points in a row.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        distance: NonNegativeF64,
        /// Offset of the first point along each row.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        offset_along_line: NonNegativeF64,
        /// How the points are clipped at the area boundary.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        clip_options: ClippingOption,
        /// How far the points stray from their places.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        irregularity: Irregularity,
    },
}

impl FillPattern {
    /// A pattern that turns with the object, without an offset of the lines or
    /// rows.
    pub fn new(line_spacing: NonNegativeF64, kind: PatternKind) -> Self {
        Self {
            angle: 0.,
            line_spacing,
            line_offset: NonNegativeF64::zero(),
            rotatable: true,
            kind,
        }
    }
}

/// How far the points of a pattern stray from their places, so that it looks
/// drawn by hand. The default is not at all.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Irregularity {
    /// The variation along a row, as a share of the distance between points.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub along_rows: UnitF64,
    /// The variation across the rows, as a share of the distance between
    /// neighbouring rows. If every other row is shifted, those are in a second
    /// pattern.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub across_rows: UnitF64,
    /// The least distance there is to be between two points in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub minimum_distance: NonNegativeF64,
}

impl Irregularity {
    /// Whether no point strays from its place.
    pub fn is_regular(&self) -> bool {
        self.along_rows == UnitF64::zero() && self.across_rows == UnitF64::zero()
    }
}

/// Clipping option for point patterns at area boundaries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ClippingOption {
    /// Clip elements at the boundary.
    #[default]
    ClipElementsAtBoundary = 0,
    /// No clipping if the element is completely inside.
    NoClippingIfCompletelyInside = 1,
    /// No clipping if the element centre is inside.
    NoClippingIfCenterInside = 2,
    /// No clipping if the element is at least partially inside.
    NoClippingIfPartiallyInside = 3,
}

/// An area symbol definition.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AreaSymbol {
    /// Common symbol properties.
    pub common: SymbolCommon,

    /// Whether the fill pattern is rotatable.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub is_rotatable: bool,

    /// The area fill colour.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub color: SymbolColor,
    /// Fill patterns applied to the area.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub patterns: Vec<FillPattern>,
    /// Minimum allowed area in mm².
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub minimum_area: NonNegativeF64,
}

impl AreaSymbol {
    /// Get the display name of this area symbol.
    pub fn name(&self) -> &str {
        &self.common.name
    }

    /// Create a new empty area symbol with the given code and name.
    pub fn new(code: Code, name: impl Into<String>) -> Self {
        let common = SymbolCommon {
            code,
            name: name.into(),
            ..Default::default()
        };
        Self {
            common,
            is_rotatable: true,
            color: SymbolColor::NoColor,
            patterns: Vec::new(),
            minimum_area: NonNegativeF64::zero(),
        }
    }

    /// Set the fill colour (builder-style).
    pub fn with_color(mut self, color: SymbolColor) -> Self {
        self.color = color;
        self
    }

    /// Add a fill pattern (builder-style).
    pub fn with_pattern(mut self, pattern: FillPattern) -> Self {
        self.patterns.push(pattern);
        self
    }

    /// Set the minimum area in mm² (builder-style).
    pub fn with_minimum_area(mut self, area: NonNegativeF64) -> Self {
        self.minimum_area = area;
        self
    }

    /// Set whether the symbol is rotatable (builder-style).
    pub fn with_rotatable(mut self, rotatable: bool) -> Self {
        self.is_rotatable = rotatable;
        self
    }

    /// Mark as a helper symbol (builder-style).
    pub fn as_helper_symbol(mut self) -> Self {
        self.common.is_helper_symbol = true;
        self
    }

    /// Every color used in this symbol definition, its patterns' included.
    pub fn colors(&self) -> Vec<ColorId> {
        crate::references::own_colors(self)
    }
}
