//! The kerning of a master.

use std::collections::{BTreeMap, HashSet};

use crate::edits::Edits;
use crate::format::Version;
use crate::glyphs::File;
use crate::plist::{number, quoted, Entry, Node};
use crate::{Error, Pairs};

pub(crate) fn read(master: &Node) -> Result<Pairs, Error> {
    let mut out = Pairs::new();
    for first in master.entries() {
        for second in first.value.entries() {
            out.insert((first.key.clone(), second.key.clone()), second.value.as_number()?);
        }
    }
    Ok(out)
}

pub(crate) fn edits(file: &File, version: Version, master: &str, new: &Pairs) -> Result<Edits, Error> {
    if new.values().any(|value| !value.is_finite()) {
        return Err(Error::NotFinite);
    }
    let mut rows: BTreeMap<&str, BTreeMap<&str, f64>> = BTreeMap::new();
    for ((first, second), value) in new {
        rows.entry(first).or_default().insert(second, *value);
    }

    let mut edits = Edits::default();
    let (text, key) = (file.text.as_str(), version.kerning());
    let masters = file.root.get(key);
    let held = masters.and_then(|masters| masters.get(master));
    if held.is_some_and(|held| has_doubles(held) || held.entries().iter().any(|first| has_doubles(&first.value))) {
        return Err(Error::Malformed(format!("the kerning of {master} names a glyph or group twice")));
    }
    match (masters, held) {
        (_, Some(held)) if rows.is_empty() && held.entries().iter().all(is_empty) => {}
        (Some(masters), Some(_)) if rows.is_empty() => match masters.entries().len() {
            1 => edits.remove(&file.root, key),
            _ => edits.remove(masters, master),
        },
        (Some(_), Some(held)) => change(&mut edits, text, held, &rows)?,
        _ if rows.is_empty() => {}
        (Some(masters), None) => edits.set(text, masters, master, written_rows(&rows)),
        (None, _) => edits.set(text, &file.root, key, dict([(master, written_rows(&rows))])),
    }
    Ok(edits)
}

/// Glyphs leaves rows without a value behind, which are no reason for an edit.
fn is_empty(row: &Entry) -> bool {
    row.value.entries().is_empty()
}

/// Whether a name stands twice, so that it isn't clear which one holds.
fn has_doubles(dict: &Node) -> bool {
    let mut seen = HashSet::new();
    !dict.entries().iter().all(|entry| seen.insert(&entry.key))
}

fn change(edits: &mut Edits, text: &str, held: &Node, rows: &BTreeMap<&str, BTreeMap<&str, f64>>) -> Result<(), Error> {
    for first in held.entries().iter().filter(|first| !is_empty(first) && !rows.contains_key(first.key.as_str())) {
        edits.remove(held, &first.key);
    }
    for (first, row) in rows {
        let Some(old) = held.get(first) else {
            edits.set(text, held, first, written_row(row));
            continue;
        };
        for second in old.entries().iter().filter(|second| !row.contains_key(second.key.as_str())) {
            edits.remove(old, &second.key);
        }
        for (second, value) in row {
            if old.get(second).map(Node::as_number).transpose()? != Some(*value) {
                edits.set(text, old, second, number(*value));
            }
        }
    }
    Ok(())
}

fn written_rows(rows: &BTreeMap<&str, BTreeMap<&str, f64>>) -> String {
    dict(rows.iter().map(|(first, row)| (*first, written_row(row))))
}

fn written_row(row: &BTreeMap<&str, f64>) -> String {
    dict(row.iter().map(|(second, value)| (*second, number(*value))))
}

fn dict<'a>(entries: impl IntoIterator<Item = (&'a str, String)>) -> String {
    let lines: String = entries.into_iter().map(|(key, value)| format!("{} = {value};\n", quoted(key))).collect();
    format!("{{\n{lines}}}")
}
