# rustyglyphs

A Rust library that reads and edits Glyphs files.

It opens a `.glyphs` file or a `.glyphspackage`, in the format versions 2, 3 and 4, and tells you what the font holds. When you change something, it replaces only the values you changed. Every other byte of the file stays as it is.

```rust,no_run
use rustyglyphs::{Glyphs, Spacing};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut file = Glyphs::open("MyFont.glyphs")?;

    let font = file.font()?;
    for master in &font.masters {
        println!("{}: {} kerning pairs", master.name, master.kerning.len());
    }

    // Give the A of the first master 10 more units on its left.
    let master = &font.masters[0];
    let layer = master.id.clone();
    file.space(&[Spacing { glyph: "A".into(), layer, left: 10.0, right: 0.0 }])?;

    // Kern A and V.
    let mut kerning = master.kerning.clone();
    kerning.insert(("A".into(), "V".into()), -80.0);
    file.set_kerning(&master.id, &kerning)?;

    for (name, text) in file.files() {
        std::fs::write(std::path::Path::new("edited").join(name), text)?;
    }
    Ok(())
}
```

A package has many files, so `files` gives you each with its name. To edit a package, write them into a copy of it: files this library doesn't read, such as the notes, are not among them.

## What it covers

| | Read | Edit |
|---|---|---|
| Masters and axes | yes | |
| Outlines, components and anchors | yes | they move with the sidebearings |
| Sidebearings and advance widths | advance widths | yes |
| Kerning groups | yes | yes |
| Kerning pairs, left to right | yes | yes |
| Feature code and glyph classes | yes | |

It doesn't read or change kerning for right-to-left or vertical text, and leaves it as it is.

When the library meets something it cannot change without guessing, it returns an error and leaves the font as it was.

Glyphs places many components itself, such as those of accented letters. If you give A 10 more units, this library leaves Aacute as wide as it was. Glyphs may then place it anew and give it the width of A. Sidebearings that follow a formula can change as well. `Alignment` and `Layer::has_linked_metrics` tell you which layers this can happen to.

## Licence

MIT or Apache 2.0, as you prefer.

Lineto makes this library. It is not affiliated with Glyphs.
