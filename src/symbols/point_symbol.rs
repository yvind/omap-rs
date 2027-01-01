use super::{AreaSymbol, LineSymbol};
#[cfg(feature = "serde")]
use crate::utils::is_default;
use crate::{
    Code, NonNegativeF64,
    colors::{ColorId, SymbolColor},
    objects::{AreaObject, LineObject, PointObject},
    symbols::SymbolCommon,
};

/// An element within a point symbol definition: a symbol of its own, and an
/// object drawn with it, in mm from the point symbol's origin.
///
/// The object's `symbol` field is not used, as the element's symbol is not in
/// the symbol set.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Element {
    /// A nested point sub-symbol with its object.
    Point {
        /// The point sub-symbol.
        symbol: Box<PointSymbol>,
        /// The object rendered by this element.
        object: Box<PointObject>,
    },
    /// A line sub-symbol with its object.
    Line {
        /// The line sub-symbol.
        symbol: Box<LineSymbol>,
        /// The object rendered by this element.
        object: Box<LineObject>,
    },
    /// An area sub-symbol with its object.
    Area {
        /// The area sub-symbol.
        symbol: Box<AreaSymbol>,
        /// The object rendered by this element.
        object: Box<AreaObject>,
    },
}

/// A point symbol definition.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PointSymbol {
    /// Common symbol properties.
    pub common: SymbolCommon,

    /// Whether the symbol is rotatable.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub is_rotatable: bool,
    /// The graphical elements that make up this symbol.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub elements: Vec<Element>,

    /// Inner circle colour.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub inner_color: SymbolColor,
    /// Outer ring colour.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub outer_color: SymbolColor,
    /// Inner circle radius in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub inner_radius: NonNegativeF64,
    /// Outer ring width in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub outer_width: NonNegativeF64,
}

impl PointSymbol {
    /// Create a new empty point symbol with the given code and name.
    pub fn new(code: Code, name: impl Into<String>) -> Self {
        let common = SymbolCommon {
            code,
            name: name.into(),
            ..Default::default()
        };
        Self {
            common,
            is_rotatable: true,
            elements: Vec::new(),
            inner_color: SymbolColor::NoColor,
            outer_color: SymbolColor::NoColor,
            inner_radius: NonNegativeF64::default(),
            outer_width: NonNegativeF64::default(),
        }
    }

    /// Get the display name of this point symbol.
    pub fn name(&self) -> &str {
        &self.common.name
    }

    /// Set the inner circle colour (builder-style).
    pub fn with_inner_color(mut self, color: SymbolColor) -> Self {
        self.inner_color = color;
        self
    }

    /// Set the outer ring colour (builder-style).
    pub fn with_outer_color(mut self, color: SymbolColor) -> Self {
        self.outer_color = color;
        self
    }

    /// Set the inner circle radius in mm (builder-style).
    pub fn with_inner_radius(mut self, radius: NonNegativeF64) -> Self {
        self.inner_radius = radius;
        self
    }

    /// Set the outer ring width in mm (builder-style).
    pub fn with_outer_width(mut self, width: NonNegativeF64) -> Self {
        self.outer_width = width;
        self
    }

    /// Add a graphical element (builder-style).
    pub fn with_element(mut self, element: Element) -> Self {
        self.elements.push(element);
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

    /// Every color used in this symbol definition, its elements' included.
    pub fn colors(&self) -> Vec<ColorId> {
        crate::references::own_colors(self)
    }
}
