//! What can go wrong reading or writing the XML format.

use std::io::BufWriter;
use std::sync::Arc;

use thiserror::Error;

/// A shorthand for results whose error is the XML format's [`Error`](enum@Error).
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// A coordinate component required while parsing geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinateComponent {
    /// The x coordinate.
    X,
    /// The y coordinate.
    Y,
}

/// Why a map could not be read from, or written to, the XML format.
#[derive(Debug, Error)]
pub enum Error {
    /// An attribute does not have a value of the kind it should have.
    #[error("cannot read the attribute {attribute}={value:?} of <{element}>")]
    BadAttribute {
        /// The element the attribute is in.
        element: String,
        /// The attribute.
        attribute: String,
        /// Its value.
        value: String,
    },
    /// The file breaks another rule of the format, which the text describes.
    #[error("{0}")]
    Malformed(String),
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
    /// The file ended before an element did.
    #[error("the file ends inside <{0}>")]
    UnexpectedEof(&'static str),
    /// The elements in this one are too deep in each other.
    #[error("the elements in <{0}> are nested too deep")]
    TooDeep(&'static str),
    /// A required element was not found, or not before one that refers to it.
    #[error("<{0}> is missing, or comes too late")]
    MissingElement(&'static str),
    /// The georeferencing section is missing the map scale.
    #[error("missing georeferencing map scale")]
    MissingMapScale,
    /// A map object is missing its type.
    #[error("missing object type")]
    MissingObjectType,
    /// A symbol is missing its id.
    #[error("missing symbol id")]
    MissingSymbolId,
    /// A symbol has an unknown type value.
    #[error("unknown symbol type {0}")]
    UnknownSymbolType(u8),
    /// An object in a point symbol does not come after a symbol that can draw it.
    #[error("an <object> of a point symbol does not come after a <symbol> that can draw it")]
    ElementSymbolObjectMismatch,
    /// A symbol id appears more than once.
    #[error("duplicate symbol id {0}")]
    DuplicateSymbolId(usize),
    /// An object refers to a symbol that the file does not have, or a number
    /// between those of others has none.
    #[error("no <symbol> has the id {0}")]
    UnknownSymbol(usize),
    /// A fill pattern has an unknown type value.
    #[error("unknown fill pattern type {0}")]
    UnknownFillPatternType(u8),
    /// A combined symbol has a component of a kind it cannot have.
    #[error("a combined symbol cannot have a {0:?} symbol as this component")]
    ComponentKind(crate::symbols::SymbolKind),
    /// A color definition is missing its id.
    #[error("missing color id")]
    MissingColorId,
    /// A combined symbol references a symbol outside the symbol set.
    #[error("symbol set index {0} out of range")]
    SymbolSetIndexOutOfRange(usize),
    /// A combined area symbol references a point or text symbol.
    #[error("a combined area symbol cannot contain {0:?} symbols")]
    CombinedSymbolContainsPointOrText(crate::symbols::SymbolKind),
    /// A combined line symbol references a non-line symbol.
    #[error("a combined line symbol cannot contain {0:?} symbols")]
    CombinedLineSymbolContainsNonLine(crate::symbols::SymbolKind),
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
    /// An element that should have only text in it has another element.
    #[error("found an element where there should be only text")]
    ElementInText,
    /// A template has an unknown type.
    #[error("unknown template type {0:?}")]
    UnknownTemplateType(String),
    /// Could not convert signed integer to unsigned integer
    #[error(transparent)]
    TryFromIntError(#[from] std::num::TryFromIntError),
    /// A view-related error.
    #[error("View error")]
    ViewError,
    /// An object-related error.
    #[error("Object error")]
    ObjectError,
    /// A map coordinate exceeds the file-format range.
    #[error("A provided map coordinate is outside the range for writing")]
    MapCoordOutOfBounds,
    /// The file describes a map that breaks one of the map's own rules, such
    /// as a combined symbol that contains itself.
    #[error(transparent)]
    Domain(#[from] crate::Error),
}

/// Failures of the underlying reader or writer become
/// [`format::Error::Io`](crate::format::Error::Io), as for every format.
impl From<Error> for crate::format::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::IoError(error) => Self::Io(error),
            Error::IntoInnerError(error) => Self::Io(error.into_error()),
            // Unwrapping keeps the OS error code, which a new error would lose.
            Error::XmlError(quick_xml::Error::Io(error)) => Self::Io(
                Arc::try_unwrap(error)
                    .unwrap_or_else(|shared| std::io::Error::new(shared.kind(), shared)),
            ),
            error => Self::Xml(error),
        }
    }
}
