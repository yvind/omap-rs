//! A Rust library for reading and writing `OpenOrienteering` Mapper (`.omap`) files.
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
/// The top-level OMAP document type.
pub mod omap;
/// Map parts (layers) and their contained objects.
pub mod parts;
mod prune;
/// Symbol definitions: point, line, area, text, and combined symbols.
pub mod symbols;
/// Background-template support (images, tracks, GDAL/OGR layers).
pub mod templates;
mod utils;
/// View settings: zoom, grid, template visibility.
pub mod view;
pub mod xml;

use std::{fmt::Debug, io::BufWriter};

pub use format::Format;
pub use geo_referencing::Transformable;
/// Re-export `geo_types` for convenience for downstream users
pub use geo_types;
pub use omap::{Omap, Standard};
pub use utils::{Code, NonNegativeF64, PositiveF64, UnitF64};

pub type Result<T, E = Error> = std::result::Result<T, E>;

use thiserror::Error;

/// A high-level section or parser context in an `.omap` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OmapSection {
    /// The XML declaration.
    XmlDeclaration,
    /// The root `map` element.
    Map,
    /// The `georeferencing` section.
    Georeferencing,
    /// The `colors` section.
    Colors,
    /// The `symbols` section.
    Symbols,
    /// The `parts` section.
    Parts,
    /// A `tags` section.
    Tags,
    /// A point object.
    PointObject,
    /// A line object.
    LineObject,
    /// An area object.
    AreaObject,
    /// A text object.
    TextObject,
    /// A point symbol.
    PointSymbol,
    /// A line symbol.
    LineSymbol,
    /// An area symbol.
    AreaSymbol,
    /// A text symbol.
    TextSymbol,
    /// A combined area symbol.
    CombinedAreaSymbol,
    /// A point-symbol element.
    Element,
    /// A fill pattern.
    FillPattern,
    /// A fill-pattern point symbol.
    FillPatternPoint,
    /// A combined-symbol private part.
    PrivatePart,
    /// A skipped combined-symbol part.
    SkippedPart,
    /// A color set.
    ColorSet,
    /// A color definition.
    Color,
    /// Templates.
    Templates,
    /// A template.
    Template,
    /// Template transformations.
    TemplateTransformations,
    /// A template pass point.
    PassPoint,
    /// A transformation matrix.
    Matrix,
    /// A coordinate wrapper element.
    CoordinateWrapper,
    /// A map part.
    MapPart,
}

/// A coordinate component required while parsing geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinateComponent {
    /// The x coordinate.
    X,
    /// The y coordinate.
    Y,
}

/// The kind of object being parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    /// A point object.
    Point,
    /// A text object.
    Text,
}

/// Errors that can occur when reading, writing, or manipulating OMAP data.
#[derive(Debug, Error)]
pub enum Error {
    /// An error when converting from str.
    #[error("An error when converting from str")]
    FromStrError,
    /// An error from the XML parser.
    #[error(transparent)]
    XmlError(#[from] quick_xml::Error),
    /// An I/O error.
    #[error(transparent)]
    IoError(#[from] std::io::Error),
    /// An error flushing an internal `BufWriter`.
    #[error(transparent)]
    IntoInnerError(#[from] std::io::IntoInnerError<BufWriter<Vec<u8>>>),
    /// The root `map` element has an unsupported XML namespace.
    #[error("unsupported OMAP XML namespace")]
    UnsupportedOmapNamespace,
    /// The root `map` element is missing its version.
    #[error("missing OMAP version")]
    MissingOmapVersion,
    /// The root `map` element has an unsupported version.
    #[error("unsupported OMAP version {0}")]
    UnsupportedOmapVersion(u8),
    /// The XML declaration has an unsupported XML version.
    #[error("unsupported XML version")]
    UnsupportedXmlVersion,
    /// A coordinate component is missing.
    #[error("missing coordinate component {0:?}")]
    MissingCoordinateComponent(CoordinateComponent),
    /// An XML attribute error.
    #[error(transparent)]
    AttrError(#[from] quick_xml::events::attributes::AttrError),
    /// A `&str` UTF-8 conversion error.
    #[error(transparent)]
    StrUtf8Error(#[from] std::str::Utf8Error),
    /// A `String` UTF-8 conversion error.
    #[error(transparent)]
    StringUtf8Error(#[from] std::string::FromUtf8Error),
    /// An XML encoding error.
    #[error(transparent)]
    EncodingError(#[from] quick_xml::encoding::EncodingError),
    /// An XML escape-sequence error.
    #[error(transparent)]
    EscapeError(#[from] quick_xml::escape::EscapeError),
    /// Map parts could not be merged (indices out of range or identical).
    #[error("Could not merge map parts. Check that the indices are different and in range")]
    MapPartMergeError,
    /// The XML declaration is missing an encoding.
    #[error("missing XML encoding")]
    MissingXmlEncoding,
    /// The XML encoding is not supported by this crate.
    #[error("unsupported XML encoding")]
    UnsupportedXmlEncoding,
    /// Failed to parse an integer.
    #[error(transparent)]
    ParseIntError(#[from] std::num::ParseIntError),
    /// Failed to parse a float.
    #[error(transparent)]
    ParseFloatError(#[from] std::num::ParseFloatError),
    /// The parser reached EOF before a section ended.
    #[error("unexpected EOF while parsing {0:?}")]
    UnexpectedEof(OmapSection),
    /// A required top-level section was not found.
    #[error("missing required OMAP section {0:?}")]
    MissingRequiredSection(OmapSection),
    /// A section appeared before another required section.
    #[error("OMAP section {section:?} appeared before required section {required_before:?}")]
    SectionOutOfOrder {
        /// The section that was encountered.
        section: OmapSection,
        /// The section that must be parsed first.
        required_before: OmapSection,
    },
    /// The georeferencing section is missing the map scale.
    #[error("missing georeferencing map scale")]
    MissingMapScale,
    /// The georeferencing section could not be parsed.
    #[error("invalid georeferencing")]
    InvalidGeoreferencing,
    /// A map object is missing its type.
    #[error("missing object type")]
    MissingObjectType,
    /// A map object references an unknown symbol id.
    #[error("unknown object symbol id {0}")]
    UnknownObjectSymbolId(i32),
    /// A parsed object is missing its geometry.
    #[error("missing {0:?} object geometry")]
    MissingObjectGeometry(ObjectKind),
    /// A text object is missing coordinate data.
    #[error("missing text object coordinates")]
    MissingTextObjectCoordinates,
    /// A symbol is missing its id.
    #[error("missing symbol id")]
    MissingSymbolId,
    /// A symbol has an unknown type value.
    #[error("unknown symbol type {0}")]
    UnknownSymbolType(u8),
    /// A point-symbol element has an unknown symbol type value.
    #[error("unknown point-symbol element symbol type {0}")]
    UnknownElementSymbolType(u8),
    /// A point-symbol element has an unknown object type value.
    #[error("unknown point-symbol element object type {0}")]
    UnknownElementObjectType(u8),
    /// A point-symbol element has mismatched symbol and object data.
    #[error("point-symbol element symbol/object type mismatch")]
    ElementSymbolObjectMismatch,
    /// A point-symbol element object appeared before its symbol.
    #[error("point-symbol element object appeared before symbol")]
    ElementObjectBeforeSymbol,
    /// A point-symbol element is missing symbol or object data.
    #[error("point-symbol element is missing symbol or object data")]
    MissingElementData,
    /// A point-symbol element is missing a required point symbol.
    #[error("point-symbol element is missing a point symbol part")]
    MissingPointSymbolElementPart,
    /// A symbol id is outside the declared symbol count.
    #[error("symbol id {0} is outside the declared symbol count")]
    SymbolIdOutOfRange(usize),
    /// A symbol id appears more than once.
    #[error("duplicate symbol id {0}")]
    DuplicateSymbolId(usize),
    /// The declared symbol count does not match the parsed symbols.
    #[error("symbol count does not match parsed symbols")]
    SymbolCountMismatch,
    /// A non-combined symbol declares combined-symbol components.
    #[error("components found in non-combined symbol")]
    ComponentsInNonCombinedSymbol,
    /// A fill pattern has an unknown type value.
    #[error("unknown fill pattern type {0}")]
    UnknownFillPatternType(u8),
    /// A point fill pattern is missing its point symbol.
    #[error("missing point symbol in point fill pattern")]
    MissingPointPatternSymbol,
    /// A private combined-symbol part has an unknown symbol type.
    #[error("unknown private part symbol type {0}")]
    UnknownPrivatePartSymbolType(u8),
    /// A private combined-symbol part is empty.
    #[error("empty private combined-symbol part")]
    EmptyPrivatePart,
    /// A color definition is missing its id.
    #[error("missing color id")]
    MissingColorId,
    /// A Bézier-curve conversion error.
    #[error(transparent)]
    BezierConversionError(#[from] linestring2bezier::Error),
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
    /// A symbol definition would create a cycle.
    #[error("cyclic symbol definition")]
    CyclicSymbolDefinition,
    /// A combined symbol references a symbol outside the symbol set.
    #[error("symbol set index {0} out of range")]
    SymbolSetIndexOutOfRange(usize),
    /// A combined area symbol references a point or text symbol.
    #[error("a combined area symbol cannot contain {0:?} symbols")]
    CombinedSymbolContainsPointOrText(symbols::SymbolKind),
    /// A combined line symbol references a non-line symbol.
    #[error("a combined line symbol cannot contain {0:?} symbols")]
    CombinedLineSymbolContainsNonLine(symbols::SymbolKind),
    /// A clipping option value is unknown.
    #[error("unknown clipping option")]
    UnknownClippingOption,
    /// A line cap style value is unknown.
    #[error("unknown line cap style")]
    UnknownCapStyle,
    /// A line join style value is unknown.
    #[error("unknown line join style")]
    UnknownJoinStyle,
    /// A mid-symbol placement value is unknown.
    #[error("unknown mid-symbol placement")]
    UnknownMidSymbolPlacement,
    /// A template-related error.
    #[error("Template error")]
    TemplateError,
    /// Could not convert signed integer to unsigned integer
    #[error(transparent)]
    TryFromIntError(#[from] std::num::TryFromIntError),
    /// A view-related error.
    #[error("View error")]
    ViewError,
    /// An object-related error.
    #[error("Object error")]
    ObjectError,
    /// A Bézier path has disconnected segments or mismatched dash-point metadata.
    #[error("invalid Bézier path")]
    InvalidBezierPath,
    /// A flattened path has mismatched dash-point metadata.
    #[error("invalid flattened path")]
    InvalidFlattenedPath,
    /// A polygon contains a nonempty ring that is not closed.
    #[error("polygon rings must be closed")]
    OpenPolygonRing,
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
    /// A map coordinate exceeds the file-format range.
    #[error("A provided map coordinate is outside the range for writing")]
    MapCoordOutOfBounds,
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
    /// A handle does not resolve to a symbol of the required kind in this set.
    #[error("the handle does not name a symbol of the required kind in this set")]
    SymbolConversionError,
    /// Tried to do a transform to WGS84, but the transform could not be done as no there were no available transform between the map coordinates and WGS84
    #[cfg(feature = "geo_ref")]
    #[error("Tried a conversion to WGS84, but no transform to WGS84 is available")]
    NoWGS84TransformAvailable,
    #[error(transparent)]
    ValidationError(#[from] ValidationError),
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
    /// A public component of a combined symbol is not owned by the symbol set.
    #[error(
        "combined symbol at index {symbol_index} has component {component_index} not in the symbol set"
    )]
    DanglingCombinedComponent {
        /// The index of the combined symbol in its symbol set.
        symbol_index: usize,
        /// The index of the component within that combined symbol.
        component_index: usize,
    },
    /// An object references a symbol that is not owned by the symbol set.
    #[error("object at index {object_index} references a symbol not in the symbol set")]
    DanglingObjectSymbol {
        /// The object's index in the map-wide object iterator.
        object_index: usize,
    },
}
