//! What a Glyphs file says, apart from how its version spells it.

use std::collections::BTreeMap;

/// Kerning values by first and second side: a glyph name, or a group, written
/// `@MMK_L_name` on the first and `@MMK_R_name` on the second side.
pub type Pairs = BTreeMap<(String, String), f64>;

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    pub units_per_em: f64,
    pub axes: Vec<Axis>,
    pub masters: Vec<Master>,
    pub glyphs: Vec<Glyph>,
    /// The glyphs of each class the feature code can name.
    pub classes: Vec<(String, Vec<String>)>,
    /// The feature code, the prefixes first. What is switched off is left out.
    pub features: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    pub name: String,
    pub tag: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Master {
    pub id: String,
    pub name: String,
    /// One value for each of [`Font::axes`].
    pub location: Vec<f64>,
    pub ascender: f64,
    pub descender: f64,
    pub cap_height: f64,
    pub x_height: f64,
    pub italic_angle: f64,
    /// The kerning from left to right.
    pub kerning: Pairs,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub name: String,
    pub unicodes: Vec<u32>,
    /// The kerning group on the left of the glyph, as the second side of a
    /// pair.
    pub left_group: Option<String>,
    /// The kerning group on the right of the glyph, as the first side of a
    /// pair.
    pub right_group: Option<String>,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// The id of the master, for the layer that draws it.
    pub id: String,
    /// The id of the master the layer belongs to.
    pub master: String,
    /// Empty for most master layers.
    pub name: String,
    pub advance: f64,
    /// A sidebearing or the advance follows a formula, on the layer or its
    /// glyph.
    pub has_linked_metrics: bool,
    pub shapes: Vec<Shape>,
    pub anchors: Vec<Anchor>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub content: Content,
    pub transform: Transform,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Contour(Contour),
    Component { glyph: String, alignment: Alignment },
    /// Anything else, such as an image, by its keys in the file.
    Other(String),
}

/// Whether Glyphs places a component itself. If so, it also sets the advance
/// of a layer that only holds components.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alignment {
    Disabled,
    /// Glyphs decides by the glyph and the settings of the font.
    Default,
    Forced,
    Horizontal,
}

/// `x' = x_scale * x + yx_scale * y + x_offset` and
/// `y' = xy_scale * x + y_scale * y + y_offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub x_scale: f64,
    pub xy_scale: f64,
    pub yx_scale: f64,
    pub y_scale: f64,
    pub x_offset: f64,
    pub y_offset: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Self { x_scale: 1.0, xy_scale: 0.0, yx_scale: 0.0, y_scale: 1.0, x_offset: 0.0, y_offset: 0.0 }
    }
}

/// The nodes in the order of the file: a closed contour starts at its last
/// node.
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    pub is_closed: bool,
    pub nodes: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub x: f64,
    pub y: f64,
    pub kind: NodeKind,
    pub is_smooth: bool,
}

/// A handle, or the kind of the segment that ends in the node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Handle,
    Line,
    Cubic,
    Quadratic,
    /// A kind only Glyphs knows, by its letter in the file.
    Other(char),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub name: String,
    pub x: f64,
    pub y: f64,
}
