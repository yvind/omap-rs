//! A Rust library for orienteering maps. It reads and writes the files of
//! `OpenOrienteering` Mapper (`.omap`) and, with the `ocd` feature, OCAD (`.ocd`).
//!
//! All map coordinates are given in millimetres on paper, relative to the
//! reference point, with the positive y-axis pointing towards magnetic north.

mod arena;
/// Color definitions: color set, spot colors, mixed colors, CMYK, RGB.
pub mod colors;
pub mod format;
/// Coordinate-reference-system and projection helpers.
pub mod geo_referencing;
/// Map objects: points, lines, areas, and text.
pub mod objects;
#[cfg(feature = "ocd")]
pub mod ocd;
/// The top-level OMAP document type.
mod omap;
/// Map parts (layers) and their contained objects.
pub mod parts;
#[cfg(any(feature = "xml", feature = "ocd"))]
mod path_builder;
mod references;
pub mod symbols;
/// Background-template support (images, tracks, GDAL/OGR layers).
pub mod templates;
mod utils;
/// View settings: zoom, grid, template visibility.
pub mod view;
mod warning;
#[cfg(feature = "xml")]
pub mod xml;

/// Compiles the code in the README.
#[cfg(all(doctest, feature = "geo_ref", feature = "xml"))]
#[doc = include_str!("../README.md")]
mod readme {}

/// Re-export `chrono` for the dates [`geo_referencing::GeoRef::initialize`] takes
#[cfg(feature = "geo_ref")]
pub use chrono;
pub use format::Format;
pub use geo_referencing::Transformable;
/// Re-export `geo_types` for convenience for downstream users
pub use geo_types;
pub use omap::Omap;
pub use utils::{Code, NonNegativeF64, PositiveF64, UnitF64};
#[cfg(feature = "xml")]
pub use xml::Standard;

pub type Result<T, E = Error> = std::result::Result<T, E>;

use thiserror::Error;

/// Errors that can occur when reading, writing, or manipulating OMAP data.
#[derive(Debug, Error)]
pub enum Error {
    /// A `&str` UTF-8 conversion error.
    #[error(transparent)]
    StrUtf8Error(#[from] std::str::Utf8Error),
    /// Map parts could not be merged (indices out of range or identical).
    #[error("Could not merge map parts. Check that the indices are different and in range")]
    MapPartMergeError,
    /// Failed to parse an integer.
    #[error(transparent)]
    ParseIntError(#[from] std::num::ParseIntError),
    /// The georeferencing section could not be parsed.
    #[error("invalid georeferencing")]
    InvalidGeoreferencing,
    /// A Bézier-curve conversion error.
    #[error(transparent)]
    BezierConversionError(#[from] linestring2bezier::Error),
    /// A color definition is missing its id.
    #[error("missing color id")]
    MissingColorId,
    /// An invalid color definition.
    #[error("Color definition error")]
    ColorError,
    /// A handle does not name a color of the kind the operation requires.
    #[error("expected a color handle of kind {expected:?}, found {found:?}")]
    ColorKindMismatch {
        /// The kinds the target handle type accepts.
        expected: &'static [colors::ColorKind],
        /// The kind the handle actually names.
        found: colors::ColorKind,
    },
    /// A combined symbol contains itself.
    #[error("a combined symbol contains itself")]
    Cycle,
    /// Could not convert signed integer to unsigned integer
    #[error(transparent)]
    TryFromIntError(#[from] std::num::TryFromIntError),
    /// An object-related error.
    #[error("Object error")]
    ObjectError,
    /// A Bézier path has disconnected segments or marks that do not match its vertices.
    #[error("invalid Bézier path")]
    InvalidBezierPath,
    /// The value is not in the unit interval `[0, 1]`.
    #[error("The value is not in the unit interval and cannot be converted to a UnitF64")]
    NotInUnitInterval,
    /// The value is negative.
    #[error("The value is not non-negative and cannot be converted to a NonNegativeF64")]
    NotNonNegativeF64,
    /// The value is negative or 0.
    #[error("The value is negative or 0 and cannot be converted to a PositiveF64")]
    NotPositiveF64,
    /// Infallible conversion (required by `From` blanket impl).
    #[error(transparent)]
    Infallible(#[from] std::convert::Infallible),
    /// An Error when parsing a [Code] from a bad string
    #[error("Tried to parse a Code from a bad string")]
    BadCode,
    /// An error from the World Magnetic Model.
    #[cfg(feature = "geo_ref")]
    #[error(transparent)]
    WmmError(#[from] world_magnetic_model::Error),
    /// A proj4 projection error.
    #[cfg(feature = "geo_ref")]
    #[error(transparent)]
    ProjError(#[from] proj_core::Error),
    /// Could not parse the crs definition to a `CrsDef` object
    #[cfg(feature = "geo_ref")]
    #[error(transparent)]
    ProjParseError(#[from] proj_wkt::ParseError),
    /// A tolerance error when calculating the scale factor during geo referencing
    #[cfg(feature = "geo_ref")]
    #[error(
        "Encountered a tolerence error when calculating the scale factor during geo referencing"
    )]
    ProjScaleToleranceError,
    /// The local CRS type denotes the absence of a CRS, so it has no definition
    #[cfg(feature = "geo_ref")]
    #[error("The local CRS type has no CRS definition")]
    LocalCrsHasNoDefinition,
    /// Only affine transforms within the same projection are available without the `geo_ref` feature
    #[error("Failed to get a coordinate transform between the old and new GeoRef")]
    CannotGetTransformBetweenDifferentGeoRef,
    /// A handle does not name a symbol of the kind the operation requires.
    #[error("expected a symbol handle of kind {expected:?}, found {found:?}")]
    SymbolKindMismatch {
        /// The kinds the target handle type accepts.
        expected: &'static [symbols::SymbolKind],
        /// The kind the handle actually names.
        found: symbols::SymbolKind,
    },
    /// Tried to do a transform to WGS84, but the transform could not be done as no there were no available transform between the map coordinates and WGS84
    #[cfg(feature = "geo_ref")]
    #[error("Tried a conversion to WGS84, but no transform to WGS84 is available")]
    NoWGS84TransformAvailable,
    #[error(transparent)]
    ValidationError(#[from] ValidationError),
    /// Reading or writing a map file failed. Boxed because a format's error can
    /// hold an [`enum@Error`].
    #[error(transparent)]
    Format(Box<format::Error>),
}

impl From<format::Error> for Error {
    fn from(error: format::Error) -> Self {
        Self::Format(Box::new(error))
    }
}

/// The reason an [`Omap`] cannot be safely serialized without losing references.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ValidationError {
    /// A symbol references a color that is not owned by the map's color set.
    #[error("symbol at index {symbol_index} references a color not in the color set")]
    DanglingSymbolColor {
        /// The index of the symbol in its symbol set.
        symbol_index: usize,
    },
    /// A combined symbol has a component, or a text symbol a framing symbol, that
    /// is not owned by the symbol set.
    #[error("symbol at index {symbol_index} references a symbol not in the symbol set")]
    DanglingSymbolReference {
        /// The index of the symbol that has the reference.
        symbol_index: usize,
    },
    /// A mixed color has a component that is not owned by the color set.
    #[error("mixed color at index {color_index} has a component not in the color set")]
    DanglingColorComponent {
        /// The index of the mixed color in its color set.
        color_index: usize,
    },
    /// A combined symbol contains itself, directly or through its components.
    #[error("combined symbol at index {symbol_index} contains itself")]
    CombinedSymbolCycle {
        /// The index of the combined symbol in its symbol set.
        symbol_index: usize,
    },
    /// An object references a symbol that is not owned by the symbol set.
    #[error("object at index {object_index} references a symbol not in the symbol set")]
    DanglingObjectSymbol {
        /// The object's index in the map-wide object iterator.
        object_index: usize,
    },
}
