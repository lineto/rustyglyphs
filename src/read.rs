//! A parsed file as a [`Font`].

use crate::format::Version;
use crate::plist::{Node, Value};
use crate::space::numbers;
use crate::{
    kerning, Alignment, Anchor, Axis, Content, Contour, Error, Font, Glyph, Glyphs, Layer, Master, NodeKind, Shape,
    Transform,
};

/// The advance of a layer that does not name one.
const ADVANCE: f64 = 600.0;

/// The axes of version 2: where a master keeps its place on each, and the
/// place where it does not.
const AXIS_KEYS: [(&str, f64); 6] = [
    ("weightValue", 100.0),
    ("widthValue", 100.0),
    ("customValue", 0.0),
    ("customValue1", 0.0),
    ("customValue2", 0.0),
    ("customValue3", 0.0),
];

/// The first axes of version 2, where the font does not name any.
const AXES: [(&str, &str); 3] = [("Weight", "wght"), ("Width", "wdth"), ("Custom", "XXXX")];

pub(crate) fn font(file: &Glyphs) -> Result<Font, Error> {
    let (root, version) = (file.root(), file.version);
    let axes = axes(root, version);
    let master = |node| master(node, root, &axes, file);
    Ok(Font {
        family: family(root),
        units_per_em: root.number("unitsPerEm", 1000.0)?,
        masters: masters(root).map(master).collect::<Result<_, _>>()?,
        axes: axes.into_iter().map(|(axis, _)| axis).collect(),
        glyphs: file.glyphs().map(|(_, _, node)| glyph(node, version)).collect::<Result<_, _>>()?,
        classes: in_use(root, "classes").map(|node| (string(node, "name"), names(&code(node, file)))).collect(),
        features: features(root, file),
    })
}

pub(crate) fn masters(root: &Node) -> impl Iterator<Item = &Node> {
    root.list("fontMaster").iter()
}

fn string(node: &Node, key: &str) -> String {
    node.text(key).unwrap_or_default().to_owned()
}

/// Version 4 keeps the name in the properties, by language.
fn family(root: &Node) -> String {
    let property = root.list("properties").iter().find(|property| property.text("key") == Some("familyNames"));
    let default = property.and_then(|property| {
        let names = property.list("values");
        names.iter().find(|name| name.text("language") == Some("dflt")).or(names.first())
    });
    root.text("familyName").or_else(|| default?.text("value")).unwrap_or_default().to_owned()
}

/// A custom parameter that is in use.
fn parameter<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    in_use(node, "customParameters").find(|each| each.text("name") == Some(name))?.get("value")
}

/// The items under `key` that are not switched off.
fn in_use<'a>(node: &'a Node, key: &str) -> impl Iterator<Item = &'a Node> {
    node.list(key).iter().filter(|node| !node.is_true("disabled"))
}

/// The axes, each with its index in [`AXIS_KEYS`], which only version 2 uses.
fn axes(root: &Node, version: Version) -> Vec<(Axis, usize)> {
    let named = |nodes: &[Node], name: &str, tag: &str| {
        let axis = |node: &Node| Axis { name: string(node, name), tag: string(node, tag) };
        nodes.iter().enumerate().map(|(index, node)| (axis(node), index)).collect()
    };
    if version > Version::Two {
        return named(root.list("axes"), "name", "tag");
    }
    if let Some(axes) = parameter(root, "Axes") {
        return named(axes.items(), "Name", "Tag");
    }
    let is_used = |index: usize| masters(root).any(|master| master.get(AXIS_KEYS[index].0).is_some());
    let axes = AXES.iter().enumerate().filter(|(index, _)| is_used(*index));
    axes.map(|(index, (name, tag))| (Axis { name: (*name).into(), tag: (*tag).into() }, index)).collect()
}

fn master(node: &Node, root: &Node, axes: &[(Axis, usize)], file: &Glyphs) -> Result<Master, Error> {
    let is_two = file.version == Version::Two;
    let place = |(_, index): &(Axis, usize)| match is_two {
        true => AXIS_KEYS.get(*index).map_or(Ok(0.0), |(key, default)| node.number(key, *default)),
        false => node.list("axesValues").get(*index).map_or(Ok(0.0), Node::as_number),
    };
    // A height that only holds for some glyphs has a filter.
    let metrics = root.list("metrics").iter().zip(node.list("metricValues"));
    let metrics: Vec<_> = metrics.filter(|(metric, _)| metric.get("filter").is_none()).collect();
    let metric = |two: &str, later: &str| match is_two {
        true => node.number(two, 0.0),
        false => {
            let value = metrics.iter().find(|(metric, _)| metric.text("type") == Some(later));
            value.map_or(Ok(0.0), |(_, value)| value.number("pos", 0.0))
        }
    };
    let id = string(node, "id");
    let kerning = file.kerning().and_then(|masters| masters.get(&id));
    Ok(Master {
        name: master_name(node),
        location: axes.iter().map(place).collect::<Result<_, _>>()?,
        ascender: metric("ascender", "ascender")?,
        descender: metric("descender", "descender")?,
        cap_height: metric("capHeight", "cap height")?,
        x_height: metric("xHeight", "x-height")?,
        italic_angle: metric("italicAngle", "italic angle")?,
        kerning: kerning.map(kerning::read).transpose()?.unwrap_or_default(),
        id,
    })
}

/// Version 2 puts the name together from its parts.
fn master_name(node: &Node) -> String {
    let given = node.text("name").or_else(|| parameter(node, "Master Name")?.as_str());
    let parts: Vec<&str> = match given {
        Some(name) => vec![name],
        None => ["weight", "width", "custom"].iter().filter_map(|key| node.text(key)).collect(),
    };
    if parts.is_empty() { "Regular".into() } else { parts.join(" ") }
}

/// The code of a class, a prefix or a feature. A package of version 4 keeps it
/// in a file of its own.
fn code(node: &Node, file: &Glyphs) -> String {
    let separate = node.text("file").and_then(|name| file.feature_file(name));
    separate.map_or_else(|| string(node, "code"), |file| file.text.clone())
}

/// The names in the code of a class, without its comments.
fn names(code: &str) -> Vec<String> {
    let lines = code.lines().map(|line| line.split('#').next().unwrap_or_default());
    lines.flat_map(str::split_whitespace).map(str::to_owned).collect()
}

fn features(root: &Node, file: &Glyphs) -> Vec<String> {
    let prefixes = in_use(root, "featurePrefixes").map(|node| code(node, file));
    let features = in_use(root, "features").map(|node| {
        let tag = node.text("tag").or_else(|| node.text("name")).unwrap_or_default();
        format!("feature {tag} {{\n{}\n}} {tag};", code(node, file).trim_end())
    });
    prefixes.chain(features).collect()
}

fn glyph(node: &Node, version: Version) -> Result<Glyph, Error> {
    let is_linked = has_linked_metrics(node, version);
    let group = |key: &str| node.text(key).map(str::to_owned);
    Ok(Glyph {
        name: string(node, "glyphname"),
        unicodes: node.get("unicode").map_or(Ok(Vec::new()), |node| unicodes(node, version))?,
        left_group: group(version.left_group()),
        right_group: group(version.right_group()),
        layers: node.list("layers").iter().map(|node| layer(node, is_linked, version)).collect::<Result<_, _>>()?,
    })
}

/// One value or several. Version 2 writes them in base 16.
fn unicodes(node: &Node, version: Version) -> Result<Vec<u32>, Error> {
    let radix = if version == Version::Two { 16 } else { 10 };
    let values = match &node.value {
        Value::Array(items) => items.iter().filter_map(Node::as_str).collect(),
        _ => node.as_str().unwrap_or_default().split(',').collect::<Vec<_>>(),
    };
    let value = |text: &str| {
        u32::from_str_radix(text.trim(), radix).map_err(|_| Error::Malformed(format!("Unicode value {text}")))
    };
    values.into_iter().filter(|text| !text.trim().is_empty()).map(value).collect()
}

fn has_linked_metrics(node: &Node, version: Version) -> bool {
    version.linked_metrics().iter().any(|key| node.get(key).is_some())
}

fn layer(node: &Node, is_linked: bool, version: Version) -> Result<Layer, Error> {
    let advance = advance(node)?;
    let anchor = |anchor: &Node| {
        let (x, y) = position(anchor, version)?;
        Ok(Anchor { name: string(anchor, "name"), x: x + origin(anchor, advance), y })
    };
    let shapes: Vec<Shape> = match version {
        Version::Two => {
            let components = node.list("components").iter().map(|node| component(node, advance, version));
            let paths = node.list("paths").iter().map(|node| contour(node, advance, version));
            components.chain(paths).collect::<Result<_, _>>()?
        }
        _ => node.list("shapes").iter().map(|node| shape(node, advance, version)).collect::<Result<_, _>>()?,
    };
    Ok(Layer {
        id: string(node, "layerId"),
        master: string(node, if node.get("associatedMasterId").is_some() { "associatedMasterId" } else { "layerId" }),
        name: string(node, "name"),
        advance,
        has_linked_metrics: is_linked || has_linked_metrics(node, version),
        shapes,
        anchors: node.list("anchors").iter().map(anchor).collect::<Result<_, _>>()?,
    })
}

pub(crate) fn advance(layer: &Node) -> Result<f64, Error> {
    layer.number("width", ADVANCE)
}

/// How much of the advance lies before the point that an x is counted from:
/// that is the left edge of a layer, its right edge or its center.
pub(crate) fn aligned(node: &Node) -> f64 {
    match node.text("orientation") {
        Some("right" | "1") => 1.0,
        Some("center" | "2") => 0.5,
        _ => 0.0,
    }
}

fn origin(node: &Node, advance: f64) -> f64 {
    aligned(node) * advance
}

/// The same for a node of a contour, by its type in the file.
pub(crate) fn aligned_node(kind: &str) -> f64 {
    match kind {
        _ if kind.contains('R') => 1.0,
        _ if kind.contains('C') => 0.5,
        _ => 0.0,
    }
}

fn position(node: &Node, version: Version) -> Result<(f64, f64), Error> {
    let values = match node.get(version.position()) {
        None => return Ok((0.0, 0.0)),
        Some(held) if version == Version::Two => {
            numbers(held.as_str().unwrap_or_default()).into_iter().map(|(_, value)| value).collect()
        }
        Some(held) => held.items().iter().map(Node::as_number).collect::<Result<Vec<_>, _>>()?,
    };
    match values[..] {
        [x, y] => Ok((x, y)),
        _ => Err(Error::Malformed("a position has not two numbers".into())),
    }
}

fn shape(node: &Node, advance: f64, version: Version) -> Result<Shape, Error> {
    if node.get("ref").is_some() {
        component(node, advance, version)
    } else if node.get("nodes").is_some() {
        contour(node, advance, version)
    } else {
        let keys: Vec<&str> = node.entries().iter().map(|entry| entry.key.as_str()).collect();
        let mut transform = transform(node, version)?;
        transform.x_offset += origin(node, advance);
        Ok(Shape { content: Content::Other(keys.join(", ")), transform })
    }
}

fn component(node: &Node, advance: f64, version: Version) -> Result<Shape, Error> {
    let alignment = match node.text("alignment") {
        Some("-1") => Alignment::Disabled,
        Some("1") => Alignment::Forced,
        Some("3") => Alignment::Horizontal,
        // How older files say it:
        _ if node.is_true("disableAlignment") => Alignment::Disabled,
        _ => Alignment::Default,
    };
    let mut transform = transform(node, version)?;
    transform.x_offset += origin(node, advance);
    Ok(Shape { content: Content::Component { glyph: string(node, version.component()), alignment }, transform })
}

/// The transform as the file has it, whatever its x is counted from.
pub(crate) fn transform(node: &Node, version: Version) -> Result<Transform, Error> {
    if version == Version::Two {
        let Some(text) = node.text("transform") else { return Ok(Transform::default()) };
        return match numbers(text)[..] {
            [(_, x_scale), (_, xy_scale), (_, yx_scale), (_, y_scale), (_, x_offset), (_, y_offset)] => {
                Ok(Transform { x_scale, xy_scale, yx_scale, y_scale, x_offset, y_offset })
            }
            _ => Err(Error::Malformed(format!("transform {text}"))),
        };
    }
    let pair = |key: &str, default: f64| match node.list(key) {
        [] => Ok((default, default)),
        [x, y] => Ok((x.as_number()?, y.as_number()?)),
        _ => Err(Error::Malformed(format!("{key} has not two numbers"))),
    };
    let (x_offset, y_offset) = pair("pos", 0.0)?;
    let (x_factor, y_factor) = pair("scale", 1.0)?;
    let (x_slant, y_slant) = pair("slant", 0.0)?;
    let (x_slant, y_slant) = (x_slant.to_radians().tan(), y_slant.to_radians().tan());
    let (sin, cos) = turn(node.number("angle", 0.0)?);
    // Scaled first, then turned, slanted and moved:
    Ok(Transform {
        x_scale: x_factor * (cos + x_slant * sin),
        xy_scale: x_factor * (sin + y_slant * cos),
        yx_scale: y_factor * (x_slant * cos - sin),
        y_scale: y_factor * (cos - y_slant * sin),
        x_offset,
        y_offset,
    })
}

/// The sine and cosine of an angle, exact for a quarter turn.
fn turn(degrees: f64) -> (f64, f64) {
    match degrees.rem_euclid(360.0) {
        0.0 => (0.0, 1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        _ => degrees.to_radians().sin_cos(),
    }
}

fn contour(node: &Node, advance: f64, version: Version) -> Result<Shape, Error> {
    let read = |node| if version == Version::Two { text_node(node) } else { self::node(node, advance) };
    let nodes = node.list("nodes").iter().map(read).collect::<Result<_, _>>()?;
    let contour = Contour { is_closed: node.is_true("closed"), nodes };
    Ok(Shape { content: Content::Contour(contour), transform: Transform::default() })
}

/// A node of version 2, such as `"50 0 CURVE SMOOTH"`.
fn text_node(node: &Node) -> Result<crate::Node, Error> {
    let text = node.as_str().unwrap_or_default();
    let mut words = text.split_whitespace();
    let mut coordinate = || words.next().and_then(|word| word.parse::<f64>().ok());
    let (Some(x), Some(y)) = (coordinate(), coordinate()) else {
        return Err(Error::Malformed(format!("node {text}")));
    };
    let kind = match words.next().unwrap_or_default() {
        "LINE" => NodeKind::Line,
        "CURVE" => NodeKind::Cubic,
        "QCURVE" => NodeKind::Quadratic,
        "OFFCURVE" => NodeKind::Handle,
        other => return Err(Error::Malformed(format!("node of type {other}"))),
    };
    Ok(crate::Node { x, y, kind, is_smooth: words.next() == Some("SMOOTH") })
}

/// A node of version 3 or 4, such as `(50,0,cs)`.
fn node(node: &Node, advance: f64) -> Result<crate::Node, Error> {
    let [x, y, kind, ..] = node.items() else {
        return Err(Error::Malformed(format!("a node is incomplete at byte {}", node.span.start)));
    };
    let letters = kind.as_str().unwrap_or_default();
    Ok(crate::Node {
        x: x.as_number()? + aligned_node(letters) * advance,
        y: y.as_number()?,
        kind: match letters.chars().next() {
            Some('l') => NodeKind::Line,
            Some('c') => NodeKind::Cubic,
            Some('q') => NodeKind::Quadratic,
            Some('o') => NodeKind::Handle,
            Some(other) => NodeKind::Other(other),
            None => return Err(Error::Malformed(format!("a node has no type at byte {}", node.span.start))),
        },
        is_smooth: letters.contains('s'),
    })
}
