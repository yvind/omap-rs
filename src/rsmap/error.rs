//! What can go wrong reading or writing a map as lines of JSON.

use thiserror::Error;

/// A shorthand for results whose error is this format's [`Error`](enum@Error).
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Why a map could not be read from, or written to, lines of JSON. Lines are counted
/// from 1.
#[derive(Debug, Error)]
pub enum Error {
    /// Reading or writing the file itself.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// The first line does not say that the file is a map.
    #[error("not a map: the first line is not `{{\"map\": ...}}`")]
    NotAMap,
    /// The file is of a later version than this crate reads.
    #[error("version {0} of the format is newer than this program can read")]
    NewerVersion(u32),
    /// The file has a merge conflict left by version control.
    #[error("line {line}: a merge conflict is not resolved")]
    Conflict {
        /// The line of the first mark of it.
        line: usize,
    },
    /// A line is not what the format has there.
    #[error("line {line}: {source}")]
    Line {
        /// The line.
        line: usize,
        /// What is wrong with it.
        source: serde_json::Error,
    },
    /// A color, symbol or part has the id of one before it.
    #[error("line {line}: an earlier line of this kind has the same id")]
    SameId {
        /// The line of the second one.
        line: usize,
    },
    /// The file has the settings of a map twice.
    #[error("line {line}: a second map starts here")]
    SecondMap {
        /// The line of the second one.
        line: usize,
    },
    /// The file does not say how the map is placed in the world.
    #[error("the file has no georeferencing")]
    NoGeoReferencing,
    /// A number of an object is infinite or NaN, which JSON does not have.
    #[error("a number of an object is infinite or not a number")]
    NotFinite,
    /// A color, symbol, template or setting cannot be written as JSON, such as one
    /// with a number that is infinite or NaN.
    #[error("a color, symbol, template or setting cannot be written: {0}")]
    Value(serde_json::Error),
    /// The map cannot be written; see [`crate::Omap::validate`].
    #[error(transparent)]
    Invalid(#[from] crate::ValidationError),
}

/// Failures of the underlying reader or writer become
/// [`format::Error::Io`](crate::format::Error::Io), as for every format.
impl From<Error> for crate::format::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Io(error) => Self::Io(error),
            error => Self::Rsmap(error),
        }
    }
}
