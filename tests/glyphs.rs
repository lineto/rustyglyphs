//! Glyphs files: what they say, and edits that leave the rest alone.
//!
//! The fonts in `data` are our own, saved by Glyphs 4: `Trial` in the versions
//! 2, 3 and 4, each as a file and a package, and `Trip` with rotated and
//! aligned parts. In `Trip-moved`, Glyphs gave three glyphs new sidebearings.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rustyglyphs::{
    Alignment, Content, Error, Font, Glyphs, Groups, Layer, NodeKind, Pairs, Spacing, Transform,
};

const TRIALS: [&str; 6] = [
    "Trial2.glyphs",
    "Trial2.glyphspackage",
    "Trial3.glyphs",
    "Trial3.glyphspackage",
    "Trial4.glyphs",
    "Trial4.glyphspackage",
];

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

fn open(name: &str) -> Glyphs {
    Glyphs::open(data(name)).unwrap()
}

fn texts(file: &Glyphs) -> BTreeMap<String, String> {
    file.files().map(|(name, text)| (name.to_owned(), text.to_owned())).collect()
}

/// The text of a font in a single file.
fn text(file: &Glyphs) -> String {
    texts(file).into_values().next().unwrap()
}

/// The lines that differ, before and after, over all files.
fn changed_lines(before: &Glyphs, after: &Glyphs) -> Vec<(String, String)> {
    let (before, after) = (texts(before), texts(after));
    assert!(before.keys().eq(after.keys()));
    let mut out = Vec::new();
    for (name, old) in &before {
        let new = &after[name];
        assert_eq!(old.lines().count(), new.lines().count(), "{name}");
        let pairs = old.lines().zip(new.lines()).filter(|(old, new)| old != new);
        out.extend(pairs.map(|(old, new)| (old.to_owned(), new.to_owned())));
    }
    out
}

fn layer<'a>(font: &'a Font, glyph: &str, id: &str) -> &'a Layer {
    let glyph = font.glyphs.iter().find(|each| each.name == glyph).unwrap();
    glyph.layers.iter().find(|each| each.id == id).unwrap()
}

fn spacing(glyph: &str, layer: &str, left: f64, right: f64) -> Spacing {
    Spacing { glyph: glyph.into(), layer: layer.into(), left, right }
}

/// The points of a layer with its components spelled out.
fn points(font: &Font, glyph: &str, id: &str) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for shape in &layer(font, glyph, id).shapes {
        let inner = match &shape.content {
            Content::Contour(contour) => contour.nodes.iter().map(|node| (node.x, node.y)).collect(),
            Content::Component { glyph, .. } => points(font, glyph, id),
            Content::Other(_) => Vec::new(),
        };
        let t = &shape.transform;
        out.extend(inner.iter().map(|(x, y)| {
            (t.x_scale * x + t.yx_scale * y + t.x_offset, t.xy_scale * x + t.y_scale * y + t.y_offset)
        }));
    }
    out
}

fn assert_moved(before: &Font, after: &Font, glyph: &str, by: f64) {
    let (old, new) = (points(before, glyph, "m01"), points(after, glyph, "m01"));
    assert_eq!(old.len(), new.len());
    for (old, new) in old.iter().zip(&new) {
        assert!((old.0 + by - new.0).abs() < 0.01 && (old.1 - new.1).abs() < 0.01, "{glyph}: {old:?} {new:?}");
    }
}

/// A one-master font of version 3 around the given glyphs.
fn font_of(glyphs: &str) -> String {
    format!("{{\n.formatVersion = 3;\nfontMaster = (\n{{\nid = m01;\n}}\n);\nglyphs = (\n{glyphs}\n);\n}}\n")
}

/// A glyph `a` with one layer that holds the given entries.
fn glyph_of(entries: &str) -> String {
    format!("{{\nglyphname = a;\nlayers = (\n{{\nlayerId = m01;\n{entries}width = 500;\n}}\n);\n}}")
}

#[test]
fn reads_the_same_font_from_every_version_and_form() {
    let fonts: Vec<Font> = TRIALS.iter().map(|name| open(name).font().unwrap()).collect();
    let font = &fonts[0];
    assert_eq!((font.family.as_str(), font.units_per_em), ("Trial", 1000.0));
    assert_eq!((font.axes[0].name.as_str(), font.axes[0].tag.as_str()), ("Weight", "wght"));
    let masters: Vec<_> = font.masters.iter().map(|m| (m.id.as_str(), m.name.as_str(), m.location[0])).collect();
    assert_eq!(masters, [("m01", "Light", 300.0), ("m02", "Bold", 700.0)]);
    let light = &font.masters[0];
    assert_eq!((light.ascender, light.descender, light.cap_height, light.x_height), (800.0, -200.0, 700.0, 500.0));
    let names: Vec<&str> = font.glyphs.iter().map(|glyph| glyph.name.as_str()).collect();
    assert_eq!(names, ["A", "V", "T", "o", "acutecomb", "Aacute", "flipped.test", "space"]);
    assert_eq!(font.classes, [("Caps".to_owned(), vec!["A".to_owned(), "Aacute".to_owned()])]);
    assert_eq!(font.features, ["languagesystem DFLT dflt;", "feature ss01 {\nsub A by V;\n} ss01;"]);
    for (name, other) in TRIALS.iter().zip(&fonts) {
        assert_eq!(other, font, "{name}");
    }
}

#[test]
fn reads_groups_and_kerning() {
    for name in TRIALS {
        let font = open(name).font().unwrap();
        let v = font.glyphs.iter().find(|glyph| glyph.name == "V").unwrap();
        assert_eq!((v.left_group.as_deref(), v.right_group.as_deref()), (Some("V"), Some("V")));
        let space = font.glyphs.iter().find(|glyph| glyph.name == "space").unwrap();
        assert_eq!((&space.left_group, &space.right_group, &space.unicodes[..]), (&None, &None, &[0x20][..]));
        let light: Vec<_> = font.masters[0].kerning.iter().map(|((l, r), v)| (l.as_str(), r.as_str(), *v)).collect();
        let expected = [
            ("@MMK_L_A", "@MMK_R_V", -80.0),
            ("@MMK_L_A", "T", -60.0),
            ("@MMK_L_T", "@MMK_R_o", -70.0),
            ("Aacute", "@MMK_R_V", -40.0),
        ];
        assert_eq!(light, expected, "{name}");
    }
}

#[test]
fn reads_outlines_components_and_anchors() {
    let font = open("Trip.glyphs").font().unwrap();
    assert_eq!((font.family.as_str(), &font.glyphs[0].unicodes[..]), ("Trip Sans", &[65, 913][..]));
    assert_eq!(font.masters[0].italic_angle, 12.0);

    let o = layer(&font, "o", "m01");
    let Content::Contour(contour) = &o.shapes[0].content else { panic!("{o:?}") };
    let first: Vec<_> = contour.nodes[..3].iter().map(|n| (n.x, n.y, n.kind, n.is_smooth)).collect();
    let expected = [
        (190.0, -10.0, NodeKind::Handle, false),
        (40.0, 160.0, NodeKind::Handle, false),
        (40.0, 250.0, NodeKind::Cubic, true),
    ];
    assert_eq!(first, expected);
    assert!(contour.is_closed && o.shapes[0].transform == Transform::default());

    let accented = layer(&font, "Aacute", "m02");
    let Content::Component { glyph, alignment } = &accented.shapes[1].content else { panic!("{accented:?}") };
    assert_eq!((glyph.as_str(), *alignment), ("acutecomb", Alignment::Default));
    assert_eq!((accented.shapes[1].transform.x_offset, accented.shapes[1].transform.y_offset), (210.0, 200.0));
    let flipped = &layer(&font, "flipped.test", "m01").shapes[0];
    assert!(matches!(flipped.content, Content::Component { alignment: Alignment::Disabled, .. }));
    assert_eq!((flipped.transform.x_scale, flipped.transform.x_offset), (-1.0, 600.0));

    // An anchor on the right is written as its distance from the advance:
    let anchors: Vec<_> = layer(&font, "mixed.test", "m01").anchors.iter().map(|a| (a.name.as_str(), a.x, a.y)).collect();
    assert_eq!(anchors, [("exit", 560.0, 0.0), ("mid", 305.0, 300.0), ("origin", 0.0, 0.0)]);
}

#[test]
fn reads_layers_beside_the_masters() {
    let font = open("Trip.glyphs").font().unwrap();
    let brace = &font.glyphs[0].layers[2];
    assert_eq!((brace.master.as_str(), brace.name.as_str(), brace.advance), ("m01", "{400}", 606.0));
    assert_eq!(font.glyphs[0].layers[0].master, "m01");
    assert!(layer(&font, "o", "m01").has_linked_metrics && !layer(&font, "A", "m01").has_linked_metrics);
}

#[test]
fn reads_rotation_and_slant() {
    let text = font_of(&glyph_of(
        "shapes = (\n{\nangle = 90;\npos = (7,8);\nref = b;\nscale = (2,3);\n},\n{\nref = b;\nslant = (45,0);\n}\n);\n",
    ));
    let font = Glyphs::parse(&text).unwrap().font().unwrap();
    let shapes = &layer(&font, "a", "m01").shapes;
    let turned = Transform { x_scale: 0.0, xy_scale: 2.0, yx_scale: -3.0, y_scale: 0.0, x_offset: 7.0, y_offset: 8.0 };
    assert_eq!(shapes[0].transform, turned);
    assert!((shapes[1].transform.yx_scale - 1.0).abs() < 1e-9 && shapes[1].transform.x_scale == 1.0);
}

#[test]
fn leaves_out_what_is_switched_off_or_holds_for_some_glyphs() {
    let text = text(&open("Trial3.glyphs"));
    let text = text.replace("code = \"sub A by V;\";", "code = \"sub A by V;\";\ndisabled = 1;");
    let text = text.replace("metrics = (\n", "metrics = (\n{\nfilter = \"case == 3\";\ntype = ascender;\n},\n");
    let text = text.replace("metricValues = (\n", "metricValues = (\n{\npos = 1;\n},\n");
    let font = Glyphs::parse(&text).unwrap().font().unwrap();
    assert_eq!(font.features, ["languagesystem DFLT dflt;"]);
    assert_eq!((font.masters[0].ascender, font.masters[0].x_height), (800.0, 500.0));
}

#[test]
fn reads_version_2_nodes_names_and_axes() {
    let text = "{\nfamilyName = Two;\nfontMaster = (\n{\ncustom = Text;\nid = M1;\nitalicAngle = 9;\nweight = Light;\nwidth = Wide;\nwidthValue = 120;\n}\n);\nglyphs = (\n{\nglyphname = a;\nlayers = (\n{\nlayerId = M1;\npaths = (\n{\nnodes = (\n\"0 0 LINE\",\n\"1 2 OFFCURVE\",\n\"3.5 4 OFFCURVE\",\n\"5 6 CURVE SMOOTH\",\n\"7 8 QCURVE\"\n);\n}\n);\nwidth = 9;\n}\n);\nunicode = \"0041,0391\";\n}\n);\nunitsPerEm = 2000;\n}\n";
    let font = Glyphs::parse(text).unwrap().font().unwrap();
    assert_eq!((font.units_per_em, font.masters[0].name.as_str()), (2000.0, "Light Wide Text"));
    assert_eq!((font.axes[0].tag.as_str(), &font.masters[0].location[..]), ("wdth", &[120.0][..]));
    assert_eq!((font.masters[0].italic_angle, &font.glyphs[0].unicodes[..]), (9.0, &[0x41, 0x391][..]));
    let Content::Contour(contour) = &layer(&font, "a", "M1").shapes[0].content else { panic!() };
    let kinds: Vec<_> = contour.nodes.iter().map(|node| (node.x, node.kind, node.is_smooth)).collect();
    let expected = [
        (0.0, NodeKind::Line, false),
        (1.0, NodeKind::Handle, false),
        (3.5, NodeKind::Handle, false),
        (5.0, NodeKind::Cubic, true),
        (7.0, NodeKind::Quadratic, false),
    ];
    assert_eq!(kinds, expected);
    assert!(!contour.is_closed);
}

#[test]
fn an_edit_without_a_change_keeps_every_byte() {
    for name in TRIALS.into_iter().chain(["Trip.glyphs"]) {
        let before = open(name);
        let font = before.font().unwrap();
        let mut after = before.clone();
        after.space(&[spacing("A", "m01", 0.0, 0.0)]).unwrap();
        for master in &font.masters {
            after.set_kerning(&master.id, &master.kerning).unwrap();
        }
        let groups = |glyph: &rustyglyphs::Glyph| Groups {
            glyph: glyph.name.clone(),
            left: glyph.left_group.clone(),
            right: glyph.right_group.clone(),
        };
        after.set_groups(&font.glyphs.iter().map(groups).collect::<Vec<_>>()).unwrap();
        assert_eq!(texts(&before), texts(&after), "{name}");
    }
    // The text itself is that of the file:
    assert_eq!(text(&open("Trip.glyphs")), std::fs::read_to_string(data("Trip.glyphs")).unwrap());
    let kerning = std::fs::read_to_string(data("Trial4.glyphspackage/kerning.plist")).unwrap();
    assert_eq!(texts(&open("Trial4.glyphspackage"))["kerning.plist"], kerning);
}

#[test]
fn moves_a_layer_as_glyphs_does() {
    let by_glyphs = open("Trip-moved.glyphs").font().unwrap();
    for glyph in ["A", "turned.test", "mixed.test"] {
        let mut file = open("Trip.glyphs");
        file.space(&[spacing(glyph, "m01", 10.0, 4.0)]).unwrap();
        let font = file.font().unwrap();
        let (ours, theirs) = (layer(&font, glyph, "m01"), layer(&by_glyphs, glyph, "m01"));
        assert_eq!((ours.advance, &ours.shapes), (theirs.advance, &theirs.shapes), "{glyph}");
        // Glyphs 4.2 misplaces anchors that are aligned to the right or center.
        let is_plain = |anchor: &&rustyglyphs::Anchor| !["exit", "mid"].contains(&anchor.name.as_str());
        let anchors = |layer: &Layer| layer.anchors.iter().filter(is_plain).cloned().collect::<Vec<_>>();
        assert_eq!(anchors(ours), anchors(theirs), "{glyph}");
    }
}

#[test]
fn moves_everything_with_a_position_and_nothing_else() {
    let before = open("Trip.glyphs");
    let mut after = before.clone();
    after.space(&[spacing("mixed.test", "m01", 10.0, 4.0)]).unwrap();
    let (old, new) = (before.font().unwrap(), after.font().unwrap());
    assert_moved(&old, &new, "mixed.test", 10.0);
    let anchors = |font: &Font| layer(font, "mixed.test", "m01").anchors.iter().map(|a| a.x).collect::<Vec<_>>();
    assert_eq!((anchors(&old), anchors(&new)), (vec![560.0, 305.0, 0.0], vec![570.0, 315.0, 10.0]));

    // The outline (4), its two components, the width, and in the background an
    // outline (4), a component and an anchor. Then two anchors and three
    // guides; the anchor at the origin gets a new line.
    let (old, new) = (text(&before), text(&after));
    let added: Vec<&str> = new.lines().filter(|line| *line == "pos = (10,0);").collect();
    assert_eq!((added.len(), new.lines().count()), (1, old.lines().count() + 1));
    let kept: Vec<&str> = new.lines().filter(|line| *line != "pos = (10,0);").collect();
    let changed: Vec<_> = old.lines().zip(kept).filter(|(old, new)| old != new).collect();
    assert_eq!(changed.len(), 4 + 2 + 1 + 4 + 1 + 1 + 2 + 3, "{changed:?}");
    for pair in [
        ("pos = (7,7);", "pos = (17,7);"),
        ("pos = (5,5);", "pos = (15,5);"),
        ("pos = (100,0);", "pos = (110,0);"),
        ("pos = (0,250);", "pos = (10,250);"),
        ("pos = (120,0);", "pos = (116,0);"),
        ("pos = (-40,0);", "pos = (-44,0);"),
        ("pos = (5,300);", "pos = (8,300);"),
    ] {
        assert!(changed.contains(&pair), "{pair:?}");
    }
}

#[test]
fn a_glyph_without_a_change_keeps_its_shape_when_its_base_moves() {
    for name in TRIALS {
        let before = open(name);
        let mut after = before.clone();
        after.space(&[spacing("A", "m01", 10.0, 5.0), spacing("o", "m01", -8.0, 0.0)]).unwrap();
        let (old, new) = (before.font().unwrap(), after.font().unwrap());
        assert_moved(&old, &new, "A", 10.0);
        assert_moved(&old, &new, "o", -8.0);
        assert_moved(&old, &new, "Aacute", 0.0);
        assert_moved(&old, &new, "flipped.test", 0.0);
        assert_eq!(layer(&new, "Aacute", "m01").advance, layer(&old, "Aacute", "m01").advance);
        assert_eq!(layer(&new, "A", "m01").advance, layer(&old, "A", "m01").advance + 15.0);
        assert_eq!(layer(&new, "A", "m02"), layer(&old, "A", "m02"), "{name}");
    }
    let before = open("Trip.glyphs");
    let mut after = before.clone();
    after.space(&[spacing("A", "m01", 10.0, 5.0)]).unwrap();
    assert_moved(&before.font().unwrap(), &after.font().unwrap(), "turned.test", 0.0);
}

#[test]
fn turned_components_keep_their_place_in_version_2() {
    // A quarter turn, a half turn and a skewed one:
    for matrix in ["0, 1, -1, 0", "-1, 0, 0, -1", "0.5, 0.3, -0.2, 0.7"] {
        let old = "transform = \"{-1, 0, 0, 1, 600, 0}\"";
        let turned = text(&open("Trial2.glyphs")).replace(old, &format!("transform = \"{{{matrix}, 600, 0}}\""));
        let before = Glyphs::parse(&turned).unwrap();
        let mut after = before.clone();
        after.space(&[spacing("A", "m01", 10.0, 5.0)]).unwrap();
        assert_ne!(text(&before), text(&after));
        assert_moved(&before.font().unwrap(), &after.font().unwrap(), "flipped.test", 0.0);
    }
}

#[test]
fn a_component_follows_the_layer_it_shows() {
    let glyph = |name: &str, shape: &str| {
        let layer = |id: &str, extra: &str| format!("{{\n{extra}layerId = {id};\nshapes = (\n{shape}\n);\nwidth = 500;\n}}");
        let brace = "associatedMasterId = m01;\nattr = {\ncoordinates = (\n400\n);\n};\n";
        let backup = "associatedMasterId = m01;\nname = \"24 Dec\";\n";
        let layers = [layer("m01", ""), layer(&format!("{name}brace"), brace), layer(&format!("{name}old"), backup)];
        format!("{{\nglyphname = {name};\nlayers = (\n{}\n);\n}}", layers.join(",\n"))
    };
    let glyphs = [glyph("a", "{\nclosed = 1;\nnodes = (\n(0,0,l)\n);\n}"), glyph("b", "{\nref = a;\n}")].join(",\n");
    let offsets = |changes: &[Spacing]| {
        let mut file = Glyphs::parse(&font_of(&glyphs)).unwrap();
        file.space(changes).unwrap();
        let font = file.font().unwrap();
        ["m01", "bbrace", "bold"].map(|id| layer(&font, "b", id).shapes[0].transform.x_offset)
    };
    // The brace layer shows the brace layer of the base, a backup its master:
    assert_eq!(offsets(&[spacing("a", "m01", 10.0, 0.0)]), [-10.0, 0.0, -10.0]);
    assert_eq!(offsets(&[spacing("a", "abrace", 7.0, 0.0)]), [0.0, -7.0, 0.0]);
}

#[test]
fn moves_version_2_text() {
    let mut file = open("Trial2.glyphs");
    file.space(&[spacing("flipped.test", "m01", 2.5, 0.0)]).unwrap();
    let expected = [
        ("transform = \"{-1, 0, 0, 1, 600, 0}\";", "transform = \"{-1, 0, 0, 1, 602.5, 0}\";"),
        ("transform = \"{0.5, 0, 0, 0.5, 30, 10}\";", "transform = \"{0.5, 0, 0, 0.5, 32.5, 10}\";"),
        ("position = \"{100, 0}\";", "position = \"{102.5, 0}\";"),
        ("width = 600;", "width = 602.5;"),
    ];
    let changed = changed_lines(&open("Trial2.glyphs"), &file);
    assert_eq!(changed, expected.map(|(old, new)| (old.to_owned(), new.to_owned())));
}

#[test]
fn changes_only_the_kerning_that_differs() {
    for name in TRIALS {
        let before = open(name);
        let mut after = before.clone();
        let mut pairs = before.font().unwrap().masters[0].kerning.clone();
        pairs.insert(("@MMK_L_A".into(), "@MMK_R_V".into()), -90.5);
        after.set_kerning("m01", &pairs).unwrap();
        let expected = ("\"@MMK_R_V\" = -80;".to_owned(), "\"@MMK_R_V\" = -90.5;".to_owned());
        assert_eq!(changed_lines(&before, &after), [expected], "{name}");
        assert_eq!(after.font().unwrap().masters[0].kerning, pairs);
    }
}

#[test]
fn adds_and_removes_kerning_in_the_order_of_glyphs() {
    let mut file = open("Trial3.glyphs");
    let pairs = [("@MMK_L_A", "@MMK_R_V", -80.0), ("@MMK_L_A", "V", 5.0), ("B", "o", 1.0), ("Aacute", "A", 2.0)];
    let pairs: Pairs = pairs.iter().map(|(l, r, v)| ((l.to_string(), r.to_string()), *v)).collect();
    file.set_kerning("m01", &pairs).unwrap();
    let text = text(&file);
    let held = text.split("kerningLTR = {\nm01 = ").nth(1).unwrap().split("m02").next().unwrap();
    let expected = "{\n\"@MMK_L_A\" = {\n\"@MMK_R_V\" = -80;\nV = 5;\n};\nAacute = {\nA = 2;\n};\nB = {\no = 1;\n};\n};\n";
    assert_eq!(held, expected);
    assert_eq!(file.font().unwrap().masters[1], open("Trial3.glyphs").font().unwrap().masters[1]);
}

#[test]
fn adds_kerning_right_before_what_it_removes() {
    let mut file = open("Trial3.glyphs");
    let pairs: Pairs = [(("@MMK_L_A".into(), "S".into()), 1.0), (("@MMK_L_S".into(), "S".into()), 2.0)].into();
    file.set_kerning("m01", &pairs).unwrap();
    assert_eq!(file.font().unwrap().masters[0].kerning, pairs);
}

#[test]
fn keeps_empty_kerning_that_glyphs_left_behind() {
    for held in ["{\na = {\n};\nb = {\nc = 1;\n};\n}", "{\na = {\n};\n}", "{\n}"] {
        let before = font_of("").replace("glyphs = (", &format!("kerningLTR = {{\nm01 = {held};\n}};\nglyphs = ("));
        let mut file = Glyphs::parse(&before).unwrap();
        let kerning = file.font().unwrap().masters[0].kerning.clone();
        file.set_kerning("m01", &kerning).unwrap();
        assert_eq!(text(&file), before);
    }
}

#[test]
fn removes_all_kerning_and_adds_it_again() {
    for name in TRIALS {
        let mut file = open(name);
        let font = file.font().unwrap();
        for master in &font.masters {
            file.set_kerning(&master.id, &Pairs::new()).unwrap();
        }
        assert!(texts(&file).values().all(|text| !text.contains("kerning")), "{name}");
        for master in font.masters.iter().rev() {
            file.set_kerning(&master.id, &master.kerning).unwrap();
        }
        assert_eq!(texts(&file), texts(&open(name)), "{name}");
    }
}

#[test]
fn a_package_without_kerning_gets_its_file() {
    let folder = std::env::temp_dir().join(format!("rustyglyphs-{}.glyphspackage", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("fontinfo.plist"), "{\n.formatVersion = 4;\nfontMaster = (\n{\nid = m01;\n},\n);\n}\n").unwrap();
    let mut file = Glyphs::open(&folder).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    file.set_kerning("m01", &Pairs::new()).unwrap();
    assert_eq!(file.files().count(), 1);
    file.set_kerning("m01", &[(("A".into(), "V".into()), -5.0)].into()).unwrap();
    assert_eq!(texts(&file)["kerning.plist"], "{\nkerningLTR = {\nm01 = {\nA = {\nV = -5;\n};\n};\n};\n}\n");
}

#[test]
fn sets_and_removes_groups() {
    for name in TRIALS {
        let mut file = open(name);
        let groups = |glyph: &str, left: Option<&str>, right: Option<&str>| Groups {
            glyph: glyph.into(),
            left: left.map(str::to_owned),
            right: right.map(str::to_owned),
        };
        file.set_groups(&[groups("V", None, Some("v-\"like\"")), groups("space", Some("1"), None)]).unwrap();
        let (old, new) = (open(name).font().unwrap(), file.font().unwrap());
        for (old, new) in old.glyphs.iter().zip(&new.glyphs) {
            let held = (new.left_group.as_deref(), new.right_group.as_deref());
            match new.name.as_str() {
                "V" => assert_eq!(held, (None, Some("v-\"like\""))),
                "space" => assert_eq!(held, (Some("1"), None)),
                _ => assert_eq!(old, new, "{name}"),
            }
        }
        // One line changed, one removed, one added:
        let count = |file: &Glyphs| file.files().map(|(_, text)| text.lines().count()).sum::<usize>();
        assert_eq!(count(&file), count(&open(name)));
    }
}

#[test]
fn edits_leave_comments_and_odd_spacing_alone() {
    let text = "// first\n{ .formatVersion=3; fontMaster=({id=m01;}); /* here */ glyphs = ( { glyphname=a; layers=({layerId=m01; width = 10 ;}); } );\n\tkerningLTR = { m01={ a = { a = 1; // one\n b=2; }; }; }; }";
    let mut file = Glyphs::parse(text).unwrap();
    file.space(&[spacing("a", "m01", 1.0, 1.0)]).unwrap();
    file.set_groups(&[Groups { glyph: "a".into(), left: Some("x".into()), right: None }]).unwrap();
    file.set_kerning("m01", &[(("a".into(), "b".into()), 3.0)].into()).unwrap();
    let expected = "// first\n{ .formatVersion=3; fontMaster=({id=m01;}); /* here */ glyphs = ( { glyphname=a; kernLeft = x; layers=({layerId=m01; width = 12 ;}); } );\n\tkerningLTR = { m01={ a = { // one\n b=3; }; }; }; }";
    assert_eq!(self::text(&file), expected);
}

#[test]
fn refuses_what_it_cannot_do_and_leaves_the_file() {
    let mut file = open("Trip.glyphs");
    let before = text(&file);
    let good = spacing("A", "m01", 10.0, 0.0);
    let unknown = |glyph: &str, layer: &str| Error::UnknownLayer { glyph: glyph.into(), layer: layer.into() };
    assert_eq!(file.space(&[good.clone(), spacing("B", "m01", 1.0, 0.0)]), Err(Error::UnknownGlyph("B".into())));
    assert_eq!(file.space(&[good, spacing("A", "m03", 1.0, 0.0)]), Err(unknown("A", "m03")));
    assert_eq!(file.space(&[spacing("A", "m01", f64::NAN, 0.0)]), Err(Error::NotFinite));
    assert_eq!(file.set_kerning("m03", &Pairs::new()), Err(Error::UnknownMaster("m03".into())));
    let endless = [(("A".into(), "V".into()), f64::INFINITY)].into();
    assert_eq!(file.set_kerning("m01", &endless), Err(Error::NotFinite));
    let groups = Groups { glyph: "B".into(), left: None, right: None };
    assert_eq!(file.set_groups(&[groups]), Err(Error::UnknownGlyph("B".into())));
    assert_eq!(text(&file), before);
}

#[test]
fn refuses_shapes_it_cannot_move() {
    for (shape, what) in [
        ("{\nnodes = (\n(0,0,c,{\nhoi = {\nwght = {\nip = (1,2);\n};\n};\n})\n);\n}", "a higher-order interpolation point"),
        ("{\nnew = 1;\n}", "a shape of an unknown kind"),
    ] {
        let mut file = Glyphs::parse(&font_of(&glyph_of(&format!("shapes = (\n{shape}\n);\n")))).unwrap();
        file.space(&[spacing("a", "m01", 0.0, 5.0)]).unwrap();
        let unsupported = Error::Unsupported { glyph: "a".into(), what: what.into() };
        assert_eq!(file.space(&[spacing("a", "m01", 5.0, 0.0)]), Err(unsupported));
    }
}

#[test]
fn moves_images_and_aligned_parts_of_version_4() {
    let text = font_of(&glyph_of(
        "backgroundImage = {\nimagePath = a.png;\npos = (1,2);\n};\nannotations = (\n{\npos = (3,4);\ntext = Look;\n}\n);\nshapes = (\n{\nnodes = (\n(0,0,l),\n(-5,0,lR),\n(0,1,lC)\n);\n},\n{\nimagePath = b.png;\npos = (5,6);\n},\n{\ngroupId = g;\n},\n{\norientation = 1;\npos = (-9,0);\nref = b;\n}\n);\n",
    ));
    let mut file = Glyphs::parse(&text.replace("Version = 3", "Version = 4")).unwrap();
    file.space(&[spacing("a", "m01", 10.0, 4.0)]).unwrap();
    let new = self::text(&file);
    for line in ["pos = (11,2);", "pos = (13,4);", "(10,0,l),", "(-9,0,lR),", "(3,1,lC)", "pos = (15,6);", "pos = (-13,0);", "width = 514;"] {
        assert!(new.contains(line), "{line} in {new}");
    }
}

#[test]
fn refuses_broken_files() {
    for text in [
        "",
        "{",
        "{ a = 1 }",
        "{ a 1; }",
        "{ a = (1 2); }",
        "{ a = \"1; }",
        "{ a = \"1\\",
        "{ a = 1; } }",
        "{ /* a = 1; }",
        "( a )",
    ] {
        assert!(matches!(Glyphs::parse(text), Err(Error::Malformed(_))), "{text}");
    }
    let deep = format!("{{ a = {}{}; }}", "(".repeat(100_000), ")".repeat(100_000));
    assert!(matches!(Glyphs::parse(&deep), Err(Error::Malformed(_))));
    assert_eq!(Glyphs::parse("{ .formatVersion = 5; }").unwrap_err(), Error::Version("5".into()));
    assert!(matches!(Glyphs::open(data("Missing.glyphs")), Err(Error::Read { .. })));
    let mut file = Glyphs::parse(&font_of(&glyph_of("")).replace("width = 500", "width = wide")).unwrap();
    assert!(matches!(file.font(), Err(Error::Malformed(_))));
    assert!(matches!(file.space(&[spacing("a", "m01", 1.0, 0.0)]), Err(Error::Malformed(_))));
}

#[test]
fn reads_escaped_names() {
    let text = "{\nfamilyName = \"a\\\"b\\\\c\\U00e9\\UD83D\\UDE00\\101\nd\";\n}";
    assert_eq!(Glyphs::parse(text).unwrap().font().unwrap().family, "a\"b\\cé😀A\nd");
}

#[test]
fn an_empty_code_point_is_none() {
    for unicode in ["\"\"", "()"] {
        let glyph = glyph_of("").replace("layers = (", &format!("unicode = {unicode};\nlayers = ("));
        assert_eq!(Glyphs::parse(&font_of(&glyph)).unwrap().font().unwrap().glyphs[0].unicodes, []);
    }
}

#[test]
fn refuses_aligned_shapes_it_cannot_move() {
    for shape in [
        "{\nnodes = (\n(0,0,cR,{\nhoi = {\nwght = {\nip = (1,2);\n};\n};\n})\n);\n}",
        "{\nnew = 1;\norientation = 1;\n}",
    ] {
        let mut file = Glyphs::parse(&font_of(&glyph_of(&format!("shapes = (\n{shape}\n);\n")))).unwrap();
        let before = text(&file);
        // Both hang on the right side, which moves only with the advance:
        let result = file.space(&[spacing("a", "m01", 0.0, 5.0)]);
        assert!(matches!(result, Err(Error::Unsupported { .. })), "{shape}: {result:?}");
        assert_eq!(text(&file), before);
        file.space(&[spacing("a", "m01", 5.0, -5.0)]).unwrap_err();
    }
}

#[test]
fn a_component_between_masters_that_move_apart_is_not_guessed_at() {
    let layer = |id: &str, extra: &str, shape: &str| {
        format!("{{\n{extra}layerId = {id};\nshapes = (\n{shape}\n);\nwidth = 500;\n}}")
    };
    let glyph = |name: &str, layers: &[String]| format!("{{\nglyphname = {name};\nlayers = (\n{}\n);\n}}", layers.join(",\n"));
    let outline = "{\nclosed = 1;\nnodes = (\n(0,0,l)\n);\n}";
    let base = glyph("a", &[layer("m01", "", outline), layer("m02", "", outline)]);
    let spaced = |extra: &str, bold: f64| {
        let shape = "{\nref = a;\n}";
        let extra = format!("associatedMasterId = m01;\n{extra}");
        let composite = glyph("b", &[layer("m01", "", shape), layer("m02", "", shape), layer("other", &extra, shape)]);
        let mut file = Glyphs::parse(&font_of(&format!("{base},\n{composite}"))).unwrap();
        file.space(&[spacing("a", "m01", 10.0, 0.0), spacing("a", "m02", bold, 0.0)])?;
        Ok(self::layer(&file.font().unwrap(), "b", "other").shapes[0].transform.x_offset)
    };
    let brace = "attr = {\ncoordinates = (\n500\n);\n};\n";
    assert!(matches!(spaced(brace, 30.0), Err(Error::Unsupported { glyph, .. }) if glyph == "b"));
    assert_eq!(spaced(brace, 10.0), Ok(-10.0));
    // A layer that takes the place of its master shows the master of the base:
    assert_eq!(spaced("attr = {\naxisRules = (\n{\nmin = 500;\n}\n);\n};\n", 30.0), Ok(-10.0));
}

#[test]
fn kerning_that_stands_twice_is_not_guessed_at() {
    for held in ["{\na = {\nb = 1;\nb = 2;\n};\n}", "{\na = {\nb = 1;\n};\na = {\nc = 2;\n};\n}"] {
        let before = font_of("").replace("glyphs = (", &format!("kerningLTR = {{\nm01 = {held};\n}};\nglyphs = ("));
        let mut file = Glyphs::parse(&before).unwrap();
        for pairs in [Pairs::new(), [(("a".into(), "b".into()), 3.0)].into()] {
            assert!(matches!(file.set_kerning("m01", &pairs), Err(Error::Malformed(_))), "{held}");
            assert_eq!(text(&file), before);
        }
    }
}
