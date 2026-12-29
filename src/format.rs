//! File formats a map is read from and written to.
//!
//! A [`Format`] turns a byte stream into an [`Omap`] and back. [`for_path`]
//! picks one by file extension, and [`all`] lists every format compiled into
//! this build, for an application's open and save dialogs.

use std::io::{Read, Write};
use std::path::Path;

use crate::Omap;
pub use crate::warning::{Issue, Warning};

/// A map read from a file, with what could not be read exactly.
#[derive(Debug, Clone)]
pub struct Reading {
    /// The map.
    pub map: Omap,
    /// What the map could not hold of the file, in the order it was met.
    pub warnings: Vec<Warning>,
}

/// A file format a map can be read from and written to.
pub trait Format: Send + Sync {
    /// The file extensions this format reads and writes, lower case and
    /// without the dot.
    fn extensions(&self) -> &'static [&'static str];

    /// Read a map, with a warning for what it could not hold of the file.
    ///
    /// # Errors
    ///
    /// Returns an error if the input is not a valid file of this format, or
    /// cannot be read.
    fn read(&self, reader: &mut dyn Read) -> Result<Reading, Error>;

    /// Write `map`, and return a warning for what the file could not hold of
    /// it, which was approximated or left out.
    ///
    /// # Errors
    ///
    /// Returns an error if the map cannot be written in this format at all,
    /// or the output cannot be written.
    fn write(&self, map: &Omap, writer: &mut dyn Write) -> Result<Vec<Warning>, Error>;
}

static FORMATS: &[&dyn Format] = &[
    #[cfg(feature = "xml")]
    &crate::xml::Xml,
    #[cfg(feature = "ocd")]
    &crate::ocd::Ocd,
    #[cfg(feature = "rsmap")]
    &crate::rsmap::Rsmap,
];

/// Every format compiled into this build.
pub fn all() -> &'static [&'static dyn Format] {
    FORMATS
}

/// The format that claims `path`'s extension, compared case-insensitively.
pub fn for_path(path: impl AsRef<Path>) -> Option<&'static dyn Format> {
    let extension = path.as_ref().extension()?.to_str()?.to_ascii_lowercase();
    all()
        .iter()
        .copied()
        .find(|format| format.extensions().contains(&extension.as_str()))
}

/// Why reading or writing a map file failed.
///
/// The variants depend on which formats are compiled in, so a `match` needs a
/// wildcard arm.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The `OpenOrienteering` Mapper XML format. A failure of the underlying
    /// reader or writer is [`Error::Io`] instead, for every format.
    #[cfg(feature = "xml")]
    #[error(transparent)]
    Xml(crate::xml::Error),
    /// The OCAD format.
    #[cfg(feature = "ocd")]
    #[error(transparent)]
    Ocd(crate::ocd::Error),
    /// Lines of JSON.
    #[cfg(feature = "rsmap")]
    #[error(transparent)]
    Rsmap(crate::rsmap::Error),
    /// Reading or writing the file itself.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// No format compiled into this build claims the file's extension.
    #[error("no format reads or writes files with the extension {0:?}")]
    UnsupportedExtension(String),
}
