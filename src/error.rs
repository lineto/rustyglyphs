use std::fmt;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A file could not be read from the disk.
    Read { path: PathBuf, reason: String },
    /// The text is not a property list, or a value has not the type its place
    /// asks for.
    Malformed(String),
    /// A format version this library was not tested with.
    Version(String),
    UnknownMaster(String),
    UnknownGlyph(String),
    UnknownLayer { glyph: String, layer: String },
    /// An edit reached a construction it cannot change without guessing.
    Unsupported { glyph: String, what: String },
    /// A new value is not a finite number.
    NotFinite,
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Read { path, reason } => write!(out, "cannot read {}: {reason}", path.display()),
            Error::Malformed(reason) => write!(out, "not a readable Glyphs file: {reason}"),
            Error::Version(version) => write!(out, "Glyphs format version {version} is not supported"),
            Error::UnknownMaster(id) => write!(out, "the font has no master {id}"),
            Error::UnknownGlyph(name) => write!(out, "the font has no glyph {name}"),
            Error::UnknownLayer { glyph, layer } => write!(out, "glyph {glyph} has no layer {layer}"),
            Error::Unsupported { glyph, what } => write!(out, "glyph {glyph} holds {what}, which cannot be edited"),
            Error::NotFinite => write!(out, "a new value is not a finite number"),
        }
    }
}

impl std::error::Error for Error {}
