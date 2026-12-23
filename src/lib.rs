//! Reading and editing Glyphs files.
//!
//! [`Glyphs`] holds a `.glyphs` file or a `.glyphspackage`, of version 2, 3 or
//! 4. [`Glyphs::font`] reads it as a [`Font`]. Edits replace only the values
//! they change, so every other byte stays as it is, including what this
//! library does not know.
//!
//! Lineto makes this library. It is not affiliated with Glyphs.

mod edits;
mod error;
mod font;
mod format;
mod glyphs;
mod groups;
mod kerning;
mod plist;
mod read;
mod space;

pub use error::Error;
pub use font::{
    Alignment, Anchor, Axis, Content, Contour, Font, Glyph, Layer, Master, Node, NodeKind, Pairs, Shape, Transform,
};
pub use glyphs::Glyphs;
pub use groups::Groups;
pub use space::Spacing;

/// Compiles the example in the readme with the tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
