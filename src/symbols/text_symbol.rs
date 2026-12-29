#[cfg(feature = "serde")]
use crate::utils::is_default;
use geo_types::Coord;

use super::{JoinStyle, PointSymbolId, SymbolCommon};
use crate::{
    Code, NonNegativeF64,
    colors::{ColorId, SymbolColor},
};

/// How a text symbol is framed.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FramingMode {
    /// An outline around each character.
    Line {
        /// Half the width of the line in mm.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        half_width: NonNegativeF64,
        /// How the corners of the line look.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        join: JoinStyle,
    },
    /// A shadow behind the text.
    Shadow {
        /// How far the shadow is from the text in mm, with positive y upwards.
        offset: Coord,
    },
    /// A filled rectangle behind the text.
    Rectangle {
        /// How far the rectangle reaches beyond the text.
        #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
        margins: TextMargins,
    },
}

/// How far the rectangle that frames a text reaches beyond it, in mm.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TextMargins {
    /// To the left.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub left: NonNegativeF64,
    /// Below.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub bottom: NonNegativeF64,
    /// To the right.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub right: NonNegativeF64,
    /// Above.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub top: NonNegativeF64,
}

/// Framing around or behind text characters.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Framing {
    /// Whether the framing is a line, a shadow or a rectangle.
    pub mode: FramingMode,
    /// Color of the line, shadow or rectangle.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub color: SymbolColor,
}

/// A line in no color.
impl Default for Framing {
    fn default() -> Self {
        Self {
            mode: FramingMode::Line {
                half_width: NonNegativeF64::default(),
                join: JoinStyle::default(),
            },
            color: SymbolColor::NoColor,
        }
    }
}

/// A line drawn below the text (underline).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LineBelow {
    /// Color of the line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub color: SymbolColor,
    /// Width of the line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub width: NonNegativeF64,
    /// Distance between the text and the line.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub distance: NonNegativeF64,
}

/// A text symbol definition.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TextSymbol {
    /// The common symbol fields
    pub common: SymbolCommon,
    /// f.ex Arial
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub font_family: String,
    /// Should not be more than 3 chars long
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub icon_text: String,
    /// Color of the text
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub color: SymbolColor,

    /// OCD custom tab positions in mm
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub custom_tabs: Vec<NonNegativeF64>,
    /// OCD underlining
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub line_below: Option<LineBelow>,

    /// as factor of original line spacing
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub line_spacing: NonNegativeF64,
    /// as a factor of the space character width
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub character_spacing: f64,
    /// The width of the space between words, as a factor of the font's.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub word_spacing: NonNegativeF64,
    /// How far the first line of a paragraph is indented, in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub first_line_indent: NonNegativeF64,
    /// How far the other lines of a paragraph are indented, in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub other_lines_indent: NonNegativeF64,
    /// this defines the font size in mm. How big the letters really are depends on the design of the font though
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub font_size: NonNegativeF64,
    /// Spacing between paragraphs in mm.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub paragraph_spacing: f64,
    /// The framing, or `None` for no framing.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub framing: Option<Framing>,
    /// The point symbol drawn behind the text, such as a sign around the number
    /// of a road.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub framing_symbol: Option<PointSymbolId>,

    /// Whether the symbol is meant for text along a path, see
    /// [`crate::objects::TextGeometry::Path`]. OCAD has a kind of symbol for it.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub follows_path: bool,
    /// is the text allowed to be rotated
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub is_rotatable: bool,
    /// How heavy the font is: [`Self::NORMAL`], [`Self::BOLD`] or another
    /// weight from 1 to 1000.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub weight: u16,
    /// italix text
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub italic: bool,
    /// underlined text
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub underline: bool,
    /// kerning (adaptive character spacing for better readability)
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_default"))]
    pub kerning: bool,
}

impl TextSymbol {
    /// The weight of a normal font.
    pub const NORMAL: u16 = 400;
    /// The weight of a bold font.
    pub const BOLD: u16 = 700;

    /// Whether the weight is nearer to bold than to normal.
    pub fn is_bold(&self) -> bool {
        self.weight >= u16::midpoint(Self::NORMAL, Self::BOLD)
    }

    /// Create a new text symbol with the given code, name, and font family.
    pub fn new(code: Code, name: impl Into<String>) -> Self {
        let common = SymbolCommon {
            code,
            name: name.into(),
            ..Default::default()
        };
        Self {
            common,
            font_family: String::from("Arial"),
            icon_text: String::new(),
            color: SymbolColor::NoColor,
            custom_tabs: Vec::new(),
            line_below: None,
            line_spacing: NonNegativeF64::one(),
            character_spacing: 0.0,
            word_spacing: NonNegativeF64::one(),
            first_line_indent: NonNegativeF64::zero(),
            other_lines_indent: NonNegativeF64::zero(),
            font_size: NonNegativeF64::clamped_from(4.0),
            paragraph_spacing: 0.0,
            framing: None,
            framing_symbol: None,
            follows_path: false,
            is_rotatable: false,
            weight: Self::NORMAL,
            italic: false,
            underline: false,
            kerning: true,
        }
    }

    /// Get the display name of this text symbol.
    pub fn name(&self) -> &str {
        &self.common.name
    }

    /// Set the font family (builder-style).
    pub fn with_font_family(mut self, family: impl Into<String>) -> Self {
        self.font_family = family.into();
        self
    }

    /// Set the font size in mm (builder-style).
    pub fn with_font_size(mut self, size: NonNegativeF64) -> Self {
        self.font_size = size;
        self
    }

    /// Set the text colour (builder-style).
    pub fn with_color(mut self, color: SymbolColor) -> Self {
        self.color = color;
        self
    }

    /// Set bold style (builder-style).
    pub fn with_bold(mut self, bold: bool) -> Self {
        self.weight = if bold { Self::BOLD } else { Self::NORMAL };
        self
    }

    /// Set italic style (builder-style).
    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    /// Set whether the symbol is rotatable (builder-style).
    pub fn with_rotatable(mut self, rotatable: bool) -> Self {
        self.is_rotatable = rotatable;
        self
    }

    /// Set line spacing as factor of original (builder-style).
    pub fn with_line_spacing(mut self, spacing: NonNegativeF64) -> Self {
        self.line_spacing = spacing;
        self
    }

    /// Mark as a helper symbol (builder-style).
    pub fn as_helper_symbol(mut self) -> Self {
        self.common.is_helper_symbol = true;
        self
    }

    /// Every color used in this symbol definition. Those of
    /// [`Self::framing_symbol`] are its own.
    pub fn colors(&self) -> Vec<ColorId> {
        crate::references::own_colors(self)
    }
}
