//! Replacements in a text, collected first and applied together.

use std::ops::Range;

use crate::plist::{quoted, Node};

#[derive(Default)]
pub(crate) struct Edits(Vec<(Range<usize>, String)>);

impl Edits {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn replace(&mut self, span: Range<usize>, text: String) {
        self.0.push((span, text));
    }

    /// Write `value` under `key` of a dictionary: in place of the value there,
    /// or as a new entry before the first later key, as Glyphs sorts them.
    pub fn set(&mut self, text: &str, dict: &Node, key: &str, value: String) {
        if let Some(node) = dict.get(key) {
            return self.replace(node.span.clone(), value);
        }
        let entries = dict.entries();
        let index = entries.iter().position(|entry| entry.key.as_str() > key).unwrap_or(entries.len());
        let at = end_before(dict, index);
        let inside = &text[dict.span.start + 1..dict.span.end];
        let space = &inside[..inside.len() - inside.trim_start().len()];
        self.replace(at..at, format!("{space}{} = {value};", quoted(key)));
    }

    /// Remove an entry with the space before it.
    pub fn remove(&mut self, dict: &Node, key: &str) {
        if let Some(index) = dict.entries().iter().position(|entry| entry.key == key) {
            self.replace(end_before(dict, index)..dict.entries()[index].span.end, String::new());
        }
    }

    pub fn apply(mut self, text: &str) -> String {
        // An insertion goes before the removal of what follows it, and
        // insertions at one place keep their order:
        self.0.sort_by_key(|(span, _)| (span.start, span.end));
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for (span, new) in self.0 {
            out.push_str(&text[at..span.start]);
            out.push_str(&new);
            at = span.end;
        }
        out.push_str(&text[at..]);
        out
    }
}

/// Where the entry before the one at `index` ends, or the opening brace.
fn end_before(dict: &Node, index: usize) -> usize {
    index.checked_sub(1).map_or(dict.span.start + 1, |before| dict.entries()[before].span.end)
}
