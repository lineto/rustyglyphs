//! The kerning groups, which each glyph names itself.

use std::collections::{BTreeMap, HashMap};

use crate::edits::Edits;
use crate::plist::quoted;
use crate::{Error, Glyphs};

/// The kerning groups of one glyph, or None for a side without one.
#[derive(Clone, Debug, PartialEq)]
pub struct Groups {
    pub glyph: String,
    pub left: Option<String>,
    pub right: Option<String>,
}

pub(crate) fn edits(font: &Glyphs, groups: &[Groups]) -> Result<BTreeMap<usize, Edits>, Error> {
    let mut left: HashMap<&str, &Groups> = groups.iter().map(|each| (each.glyph.as_str(), each)).collect();
    let mut out: BTreeMap<usize, Edits> = BTreeMap::new();
    for (file, text, node) in font.glyphs() {
        let Some(new) = node.text("glyphname").and_then(|name| left.remove(name)) else { continue };
        let edits = out.entry(file).or_default();
        for (key, name) in [(font.version.left_group(), &new.left), (font.version.right_group(), &new.right)] {
            match name {
                _ if node.text(key) == name.as_deref() => {}
                Some(name) => edits.set(text, node, key, quoted(name)),
                None => edits.remove(node, key),
            }
        }
    }
    match left.into_keys().min() {
        Some(unknown) => Err(Error::UnknownGlyph(unknown.to_owned())),
        None => Ok(out),
    }
}
