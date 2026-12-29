//! A Rust library for orienteering maps. It reads and writes the files of
//! `OpenOrienteering` Mapper (`.omap`) and, with the `ocd` feature, OCAD (`.ocd`).
//! With the `rsmap` feature it also has a format of its own, which holds all of a
//! map.
//!
//! All map coordinates are given in millimetres on paper, relative to the
//! reference point, with the positive y-axis pointing towards magnetic north.

/// The collection behind every set in a map.
mod collection;
/// Color definitions: color set, spot colors, mixed colors, CMYK, RGB.
pub mod colors;
pub mod format;
/// Coordinate-reference-system and projection helpers.
pub mod geo_referencing;
mod import;
/// Map objects: points, lines, areas, and text.
pub mod objects;
#[cfg(feature = "ocd")]
pub mod ocd;
/// The top-level OMAP document type.
mod omap;
/// Map parts (layers).
pub mod parts;
#[cfg(any(feature = "xml", feature = "ocd"))]
mod path_builder;
mod references;
#[cfg(feature = "rsmap")]
pub mod rsmap;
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
pub(crate) use collection::Collection;
pub use collection::{Changes, Entry, Handle, Iter, Kind};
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
    /// A position is past the end of a collection.
    #[error("position {position} is out of range for a collection of {len}")]
    PositionOutOfRange {
        /// The position asked for.
        position: usize,
        /// The number of items in the collection.
        len: usize,
    },
    /// The last part cannot be removed.
    #[error("a map always has at least one part, so its last part cannot be removed")]
    LastPart,
    /// Failed to parse an integer.
    #[error(transparent)]
    ParseIntError(#[from] std::num::ParseIntError),
    /// The georeferencing section could not be parsed.
    #[error("invalid georeferencing")]
    InvalidGeoreferencing,
    /// A Bézier-curve conversion error.
    #[error(transparent)]
    BezierConversionError(#[from] linestring2bezier::Error),
    /// An invalid color definition.
    #[error("Color definition error")]
    ColorError,
    /// A combined symbol contains itself.
    #[error("a combined symbol contains itself")]
    Cycle,
    /// The handle names nothing here: what it named was removed, or it is
    /// from another map.
    #[error("the handle names nothing here")]
    NotFound,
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

/// Why a map cannot be written.
///
/// A reference to a removed color or symbol is not an error. It is written as
/// none. A foreign reference is one issued by another map's set, such as a
/// symbol handle copied from another map and not remapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ValidationError {
    /// A mixed color mixes in a spot color from another map.
    #[error("color at index {color_index} mixes in a color from another map")]
    ForeignColorComponent {
        /// The index (priority) of the mixed color in its color set.
        color_index: usize,
    },
    /// A symbol uses a color from another map.
    #[error("symbol at index {symbol_index} uses a color from another map")]
    ForeignSymbolColor {
        /// The index of the symbol in its symbol set.
        symbol_index: usize,
    },
    /// A public component of a combined symbol, or the framing symbol of a text
    /// symbol, is from another map.
    #[error("symbol at index {symbol_index} refers to a symbol from another map")]
    ForeignSymbolReference {
        /// The index of the symbol that has the reference.
        symbol_index: usize,
    },
    /// A combined symbol contains itself, directly or through its components.
    #[error("combined symbol at index {symbol_index} contains itself")]
    CombinedSymbolCycle {
        /// The index of the combined symbol in its symbol set.
        symbol_index: usize,
    },
    /// An object has a symbol from another map.
    #[error("object at index {object_index} has a symbol from another map")]
    ForeignObjectSymbol {
        /// The object's index in [`crate::objects::MapObjects::values`].
        object_index: usize,
    },
    /// An object is in a part that is not in the map, because the part is from
    /// another map or the parts were replaced.
    #[error("object at index {object_index} is in a part not in the map")]
    ObjectInMissingPart {
        /// The object's index in [`crate::objects::MapObjects::values`].
        object_index: usize,
    },
}
