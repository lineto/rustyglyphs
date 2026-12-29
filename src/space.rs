//! New sidebearings, written into the layers they change.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use crate::edits::Edits;
use crate::format::Version;
use crate::plist::{number, Node, Value};
use crate::read::{advance, aligned, aligned_node, transform};
use crate::{Error, Glyphs};

/// New sidebearings of one layer: how much each side grows.
#[derive(Clone, Debug, PartialEq)]
pub struct Spacing {
    pub glyph: String,
    /// The id of the layer, which is that of the master for the layer that
    /// draws it.
    pub layer: String,
    pub left: f64,
    pub right: f64,
}

pub(crate) fn edits(font: &Glyphs, changes: &[Spacing]) -> Result<BTreeMap<usize, Edits>, Error> {
    if changes.iter().any(|each| !each.left.is_finite() || !each.right.is_finite()) {
        return Err(Error::NotFinite);
    }
    let layers = font.glyphs().map(|(_, _, node)| (glyph_name(node), node.list("layers")));
    let mut spacer = Spacer { version: font.version, layers: layers.collect(), changes: HashMap::new() };
    for each in changes {
        let layers = spacer.layers.get(each.glyph.as_str()).ok_or_else(|| Error::UnknownGlyph(each.glyph.clone()))?;
        if !layers.iter().any(|layer| id(layer) == each.layer) {
            return Err(Error::UnknownLayer { glyph: each.glyph.clone(), layer: each.layer.clone() });
        }
        spacer.changes.entry(&each.glyph).or_default().insert(&each.layer, (each.left, each.right));
    }

    let mut out: BTreeMap<usize, Edits> = BTreeMap::new();
    for (file, text, node) in font.glyphs() {
        let edits = out.entry(file).or_default();
        let mut writer = Writer { version: font.version, text, glyph: glyph_name(node), edits };
        for layer in node.list("layers") {
            spacer.layer(layer, &mut writer)?;
        }
    }
    Ok(out)
}

fn glyph_name(node: &Node) -> &str {
    node.text("glyphname").unwrap_or_default()
}

fn id(layer: &Node) -> &str {
    layer.text("layerId").unwrap_or_default()
}

fn master(layer: &Node) -> &str {
    layer.text("associatedMasterId").unwrap_or_else(|| id(layer))
}

/// What sets a layer between the masters apart from the other layers of its
/// master: its place on the axes, or in version 2 its name. None for a master
/// layer and for a backup.
fn place(layer: &Node) -> Option<Vec<&str>> {
    fn collect<'a>(node: &'a Node, out: &mut Vec<&'a str>) {
        match &node.value {
            Value::Text(text) => out.push(text),
            Value::Array(items) => items.iter().for_each(|item| collect(item, out)),
            Value::Dict(entries) => entries.iter().for_each(|entry| {
                out.push(&entry.key);
                collect(&entry.value, out);
            }),
        }
    }
    let mut out = Vec::new();
    for key in ["coordinates", "axisRules"] {
        layer.get("attr").and_then(|attr| attr.get(key)).into_iter().for_each(|node| collect(node, &mut out));
    }
    if out.is_empty() {
        out.extend(layer.text("name").filter(|name| name.contains(['{', '['])));
    }
    Some(out).filter(|out| !out.is_empty())
}

/// Whether a layer stands at a place of its own on the axes.
fn is_between(layer: &Node) -> bool {
    let has_place = layer.get("attr").is_some_and(|attr| attr.get("coordinates").is_some());
    has_place || layer.text("name").is_some_and(|name| name.contains('{'))
}

struct Spacer<'a> {
    version: Version,
    layers: HashMap<&'a str, &'a [Node]>,
    /// The left and right change by glyph and layer.
    changes: HashMap<&'a str, HashMap<&'a str, (f64, f64)>>,
}

impl<'a> Spacer<'a> {
    fn layer(&self, node: &Node, writer: &mut Writer) -> Result<(), Error> {
        let changes = self.changes.get(writer.glyph);
        let (left, right) = changes.and_then(|layers| layers.get(id(node))).copied().unwrap_or_default();
        if left + right != 0.0 {
            writer.set(node, "width", number(advance(node)? + left + right));
        }
        let edges = Edges { left, right };
        self.parts(node, node, edges, writer)?;
        node.get("background").map_or(Ok(()), |background| self.parts(background, node, edges, writer))
    }

    /// Move what `node` holds, which is `layer` or its background.
    fn parts(&self, node: &Node, layer: &Node, edges: Edges, writer: &mut Writer) -> Result<(), Error> {
        let contours = if self.version == Version::Two { "paths" } else { "shapes" };
        for shape in node.list(contours) {
            if shape.get("nodes").is_some() {
                shape.list("nodes").iter().try_for_each(|node| writer.node(node, edges))?;
            } else if shape.get("ref").is_some() {
                self.component(shape, layer, edges, writer)?;
            } else if shape.get("imagePath").is_some() || shape.get("imageURL").is_some() {
                writer.position(shape, "pos", edges.shift(aligned(shape)), 0.0)?;
            } else if shape.get("groupId").is_none() && edges.shift(aligned(shape)) != 0.0 {
                return Err(writer.unsupported("a shape of an unknown kind"));
            }
        }
        for component in node.list("components") {
            self.component(component, layer, edges, writer)?;
        }
        for part in ["anchors", self.version.guides(), "annotations"].iter().flat_map(|key| node.list(key)) {
            writer.position(part, self.version.position(), edges.shift(aligned(part)), 0.0)?;
        }
        if let Some(image) = node.get("backgroundImage") {
            writer.offset(image, edges.shift(0.0), 0.0)?;
        }
        Ok(())
    }

    /// Move a component, and also back by the change of its glyph.
    fn component(&self, node: &Node, layer: &Node, edges: Edges, writer: &mut Writer) -> Result<(), Error> {
        let base = self.change_of(node, layer, writer)?;
        // The glyph of a component moves inside the transform:
        let transform = transform(node, self.version)?;
        let x = edges.shift(aligned(node)) - transform.x_scale * base;
        writer.offset(node, x, -transform.xy_scale * base)
    }

    /// The left change of the layer that a component in `layer` shows.
    fn change_of(&self, component: &Node, layer: &Node, writer: &Writer) -> Result<f64, Error> {
        let glyph = component.text(self.version.component()).unwrap_or_default();
        let Some(changes) = self.changes.get(glyph) else { return Ok(0.0) };
        let master = component.text("masterId").unwrap_or_else(|| master(layer));
        let place = place(layer);
        let same = self.layers[glyph].iter().find(|base| {
            place.is_some() && self::master(base) == master && self::place(base) == place
        });
        let left = |id: &str| changes.get(id).map_or(0.0, |(left, _)| *left);
        // Between the masters, Glyphs interpolates a base without that layer:
        if same.is_none() && component.get("masterId").is_none() && is_between(layer) {
            let mut drawn = self.layers[glyph].iter().filter(|base| self::master(base) == id(base) || is_between(base));
            if drawn.any(|base| left(id(base)) != left(master)) {
                return Err(writer.unsupported("a component of a glyph without the same layer"));
            }
        }
        Ok(left(same.map_or(master, id)))
    }
}

/// The change of a layer.
#[derive(Clone, Copy)]
struct Edges {
    left: f64,
    right: f64,
}

impl Edges {
    /// How much an x changes that is counted from a part of the advance.
    fn shift(self, aligned: f64) -> f64 {
        self.left - aligned * (self.left + self.right)
    }
}

/// Writes the edits of one glyph.
struct Writer<'a> {
    version: Version,
    text: &'a str,
    glyph: &'a str,
    edits: &'a mut Edits,
}

impl Writer<'_> {
    fn unsupported(&self, what: &str) -> Error {
        Error::Unsupported { glyph: self.glyph.to_owned(), what: what.to_owned() }
    }

    fn set(&mut self, node: &Node, key: &str, value: String) {
        self.edits.set(self.text, node, key, value);
    }

    fn node(&mut self, node: &Node, edges: Edges) -> Result<(), Error> {
        if self.version == Version::Two {
            return self.numbers(node, &[(0, edges.shift(0.0))]);
        }
        let kind = node.items().get(2).and_then(Node::as_str).unwrap_or_default();
        let hoi = node.items().get(3).and_then(|attr| attr.get("hoi"));
        let x = edges.shift(aligned_node(kind));
        if x != 0.0 && hoi.is_some_and(|hoi| hoi.entries().iter().any(|axis| axis.value.get("ip").is_some())) {
            return Err(self.unsupported("a higher-order interpolation point"));
        }
        self.add(node.items().first(), x)
    }

    /// Move a component or an image, which has a transform in version 2.
    fn offset(&mut self, node: &Node, x: f64, y: f64) -> Result<(), Error> {
        if self.version > Version::Two {
            return self.position(node, "pos", x, y);
        }
        match node.get("transform") {
            Some(held) => self.numbers(held, &[(4, x), (5, y)]),
            None if (x, y) == (0.0, 0.0) => Ok(()),
            None => {
                self.set(node, "transform", format!("\"{{1, 0, 0, 1, {}, {}}}\"", number(x), number(y)));
                Ok(())
            }
        }
    }

    fn position(&mut self, node: &Node, key: &str, x: f64, y: f64) -> Result<(), Error> {
        let is_two = self.version == Version::Two;
        match node.get(key) {
            Some(held) if is_two => self.numbers(held, &[(0, x), (1, y)]),
            Some(held) => {
                self.add(held.items().first(), x)?;
                self.add(held.items().get(1), y)
            }
            None if (x, y) == (0.0, 0.0) => Ok(()),
            None => {
                let (x, y) = (number(x), number(y));
                self.set(node, key, if is_two { format!("\"{{{x}, {y}}}\"") } else { format!("({x},{y})") });
                Ok(())
            }
        }
    }

    fn add(&mut self, node: Option<&Node>, by: f64) -> Result<(), Error> {
        if by != 0.0 {
            let node = node.ok_or_else(|| Error::Malformed(format!("a position is incomplete in {}", self.glyph)))?;
            self.edits.replace(node.span.clone(), number(node.as_number()? + by));
        }
        Ok(())
    }

    /// Add to some of the numbers in a string of version 2.
    fn numbers(&mut self, node: &Node, changes: &[(usize, f64)]) -> Result<(), Error> {
        // No escapes come before the numbers, so the places in the file match:
        let found = numbers(&self.text[node.span.clone()]);
        for (index, by) in changes.iter().filter(|(_, by)| *by != 0.0) {
            let (span, value) = found
                .get(*index)
                .ok_or_else(|| Error::Malformed(format!("a position is incomplete in {}", self.glyph)))?;
            let start = node.span.start;
            self.edits.replace(start + span.start..start + span.end, number(value + by));
        }
        Ok(())
    }
}

/// The numbers in a string of version 2, such as `"{1, 0, 0, 1, 20, 0}"`, and
/// where they stand.
pub(crate) fn numbers(text: &str) -> Vec<(Range<usize>, f64)> {
    let mut out = Vec::new();
    let mut start = 0;
    for word in text.split(|c: char| c.is_whitespace() || "{},\"".contains(c)) {
        if let Some(number) = word.parse().ok().filter(|number: &f64| number.is_finite()) {
            out.push((start..start + word.len(), number));
        }
        // Every separator is one byte or a space:
        start += word.len() + text[start + word.len()..].chars().next().map_or(0, char::len_utf8);
    }
    out
}
