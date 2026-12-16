//! What can go wrong reading or writing the XML format.

use std::sync::Arc;

use thiserror::Error;

use crate::xml::nesting::MAX_NESTED_SYMBOLS;

/// A shorthand for results whose error is the XML format's [`Error`](enum@Error).
pub type Result<T, E = Error> = std::result::Result<T, E>;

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
    /// A required attribute was not found.
    #[error("<{element}> has no attribute {attribute}")]
    MissingAttribute {
        /// The element the attribute should be in.
        element: String,
        /// The attribute.
        attribute: &'static str,
    },
    /// The file breaks another rule of the format, which the text describes.
    #[error("{0}")]
    Malformed(String),
    /// A combined symbol or an object refers to a symbol that the file does not
    /// have, or a number between those of others has none.
    #[error("no <symbol> has the id {0}")]
    UnknownSymbol(usize),
    /// A combined symbol has a component of a kind it cannot have.
    #[error("a combined symbol cannot have a {0:?} symbol as this component")]
    ComponentKind(crate::symbols::SymbolKind),
    /// An object uses a symbol of a kind it cannot be drawn with, such as a
    /// point object with a line symbol.
    #[error("a {object:?} object cannot be drawn with a {found:?} symbol")]
    SymbolKindMismatch {
        /// The kind of the object.
        object: crate::objects::ObjectKind,
        /// The kind of the symbol.
        found: crate::symbols::SymbolKind,
    },
    /// An error from the XML parser.
    #[error(transparent)]
    XmlError(#[from] quick_xml::Error),
    /// An I/O error.
    #[error(transparent)]
    IoError(#[from] std::io::Error),
    /// The root `map` element has an unsupported version.
    #[error("unsupported OMAP version {0}")]
    UnsupportedOmapVersion(u8),
    /// An XML attribute error.
    #[error(transparent)]
    AttrError(#[from] quick_xml::events::attributes::AttrError),
    /// An XML escape-sequence error.
    #[error(transparent)]
    EscapeError(#[from] quick_xml::escape::EscapeError),
    /// The file ended before an element did.
    #[error("the file ends inside <{0}>")]
    UnexpectedEof(&'static str),
    /// Too many symbols are in each other, when reading or writing.
    #[error("more than {MAX_NESTED_SYMBOLS} symbols are in each other")]
    TooDeep,
    /// A required element was not found, or not before one that refers to it.
    #[error("<{0}> is missing, or comes too late")]
    MissingElement(&'static str),
    /// An element that should have only text in it has another element.
    #[error("found an element where there should be only text")]
    ElementInText,
    /// A template has an unknown type.
    #[error("unknown template type {0:?}")]
    UnknownTemplateType(String),
    /// A map coordinate exceeds the file-format range.
    #[error("A provided map coordinate is outside the range for writing")]
    MapCoordOutOfBounds,
    /// The map cannot be written; see [`crate::Omap::validate`].
    #[error(transparent)]
    Invalid(#[from] crate::ValidationError),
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
            // Unwrapping keeps the OS error code, which a new error would lose.
            Error::XmlError(quick_xml::Error::Io(error)) => Self::Io(
                Arc::try_unwrap(error)
                    .unwrap_or_else(|shared| std::io::Error::new(shared.kind(), shared)),
            ),
            error => Self::Xml(error),
        }
    }
}
