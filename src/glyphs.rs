use std::collections::BTreeMap;
use std::path::Path;
use std::{fs, io};

use crate::edits::Edits;
use crate::format::Version;
use crate::plist::{self, Node, Value};
use crate::{groups, kerning, read, space, Error, Font, Groups, Pairs, Spacing};

const KERNING: &str = "kerning.plist";
const GLYPHS: &str = "glyphs/";
const FEATURES: &str = "features/";

/// A Glyphs file or package.
#[derive(Clone, Debug)]
pub struct Glyphs {
    pub(crate) version: Version,
    is_package: bool,
    /// The first one holds the font, and in a single file also the glyphs.
    files: Vec<File>,
}

#[derive(Clone, Debug)]
pub(crate) struct File {
    pub name: String,
    pub text: String,
    /// The parsed text. Feature code is a single string.
    pub root: Node,
}

impl File {
    fn new(name: String, text: String) -> Result<Self, Error> {
        let root = match name.starts_with(FEATURES) {
            true => Node { span: 0..text.len(), value: Value::Text(text.clone()) },
            false => plist::parse(&text).map_err(|error| match error {
                Error::Malformed(reason) => Error::Malformed(format!("{name}: {reason}")),
                other => other,
            })?,
        };
        Ok(Self { name, text, root })
    }
}

impl Glyphs {
    /// A font in a single file, which [`files`](Self::files) then calls
    /// `font.glyphs`.
    pub fn parse(text: &str) -> Result<Self, Error> {
        Self::new(vec![File::new("font.glyphs".into(), text.to_owned())?], false)
    }

    /// Open a `.glyphs` file or a `.glyphspackage`, which is a folder.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        if !path.is_dir() {
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            return Self::new(vec![File::new(name, read_text(path)?)?], false);
        }
        let mut files = vec![package_file(path, "fontinfo.plist")?];
        if path.join(KERNING).exists() {
            files.push(package_file(path, KERNING)?);
        }
        let order = match path.join("order.plist") {
            order if order.exists() => plist::parse(&read_text(&order)?)?,
            _ => Node { span: 0..0, value: Value::Array(Vec::new()) },
        };
        let mut glyphs = package_folder(path, GLYPHS, "glyph")?;
        let place = |file: &File| order.items().iter().position(|name| name.as_str() == file.root.text("glyphname"));
        glyphs.sort_by_cached_key(|file| place(file).unwrap_or(usize::MAX));
        files.append(&mut glyphs);
        files.append(&mut package_folder(path, FEATURES, "fea")?);
        Self::new(files, true)
    }

    fn new(files: Vec<File>, is_package: bool) -> Result<Self, Error> {
        if !matches!(files[0].root.value, Value::Dict(_)) {
            return Err(Error::Malformed("no font".into()));
        }
        Ok(Self { version: Version::of(&files[0].root)?, is_package, files })
    }

    /// The name and the text of each file as it stands, with the edits so far.
    /// Names in a package are relative to it, such as `glyphs/A_.glyph`. Files
    /// of a package that this library does not read, such as its notes, are
    /// left out.
    pub fn files(&self) -> impl Iterator<Item = (&str, &str)> {
        self.files.iter().map(|file| (file.name.as_str(), file.text.as_str()))
    }

    pub fn font(&self) -> Result<Font, Error> {
        read::font(self)
    }

    /// Change sidebearings. Everything with a position in a layer moves with
    /// its left side, except hints. A component of a changed glyph moves back
    /// by the change, so a glyph without one keeps its shape. After an error
    /// the font is as before.
    ///
    /// Glyphs may undo a change where it sets sidebearings itself: see
    /// [`Layer::has_linked_metrics`](crate::Layer) and
    /// [`Alignment`](crate::Alignment).
    pub fn space(&mut self, changes: &[Spacing]) -> Result<(), Error> {
        let edits = space::edits(self, changes)?;
        self.apply(edits)
    }

    /// Replace the kerning of a master from left to right.
    pub fn set_kerning(&mut self, master: &str, pairs: &Pairs) -> Result<(), Error> {
        if !read::masters(self.root()).any(|node| node.text("id") == Some(master)) {
            return Err(Error::UnknownMaster(master.to_owned()));
        }
        let index = self.kerning_file();
        let mut file = match index {
            Some(index) => self.files[index].clone(),
            None => File::new(KERNING.into(), "{\n}\n".into())?,
        };
        let edits = kerning::edits(&file, self.version, master, pairs)?;
        if edits.is_empty() {
            return Ok(());
        }
        file = File::new(file.name, edits.apply(&file.text))?;
        match index {
            Some(index) => self.files[index] = file,
            None => self.files.insert(1, file),
        }
        Ok(())
    }

    /// Set the kerning groups of glyphs, on both sides. After an error the font
    /// is as before.
    pub fn set_groups(&mut self, groups: &[Groups]) -> Result<(), Error> {
        let edits = groups::edits(self, groups)?;
        self.apply(edits)
    }

    pub(crate) fn root(&self) -> &Node {
        &self.files[0].root
    }

    pub(crate) fn file(&self, name: &str) -> Option<&File> {
        self.files.iter().find(|file| file.name == name)
    }

    pub(crate) fn feature_file(&self, name: &str) -> Option<&File> {
        self.file(&format!("{FEATURES}{name}"))
    }

    /// The file that holds the kerning, unless it is still to be made.
    fn kerning_file(&self) -> Option<usize> {
        match self.is_package && self.version == Version::Four {
            true => self.files.iter().position(|file| file.name == KERNING),
            false => Some(0),
        }
    }

    pub(crate) fn kerning(&self) -> Option<&Node> {
        self.files[self.kerning_file()?].root.get(self.version.kerning())
    }

    /// Each glyph with the index and the text of its file.
    pub(crate) fn glyphs(&self) -> impl Iterator<Item = (usize, &str, &Node)> {
        self.files.iter().enumerate().flat_map(|(index, file)| {
            let nodes = match self.is_package {
                false => file.root.list("glyphs"),
                true if file.name.starts_with(GLYPHS) => std::slice::from_ref(&file.root),
                true => &[],
            };
            nodes.iter().map(move |node| (index, file.text.as_str(), node))
        })
    }

    /// Apply the edits of each file, or none if one of them fails.
    fn apply(&mut self, edits: BTreeMap<usize, Edits>) -> Result<(), Error> {
        let changed = edits.into_iter().filter(|(_, edits)| !edits.is_empty()).map(|(index, edits)| {
            let file = &self.files[index];
            Ok((index, File::new(file.name.clone(), edits.apply(&file.text))?))
        });
        for (index, file) in changed.collect::<Result<Vec<_>, Error>>()? {
            self.files[index] = file;
        }
        Ok(())
    }
}

fn read_error(path: &Path, error: io::Error) -> Error {
    Error::Read { path: path.to_owned(), reason: error.to_string() }
}

fn read_text(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(|error| read_error(path, error))
}

fn package_file(package: &Path, name: &str) -> Result<File, Error> {
    File::new(name.to_owned(), read_text(&package.join(name))?)
}

/// The files of one kind in a folder of a package, by name.
fn package_folder(package: &Path, folder: &str, extension: &str) -> Result<Vec<File>, Error> {
    let path = package.join(folder);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(&path).map_err(|error| read_error(&path, error))? {
        let name = entry.map_err(|error| read_error(&path, error))?.file_name().to_string_lossy().into_owned();
        // Some disks leave a hidden twin beside each file.
        if !name.starts_with('.') && Path::new(&name).extension().is_some_and(|found| found == extension) {
            names.push(name);
        }
    }
    names.sort();
    names.iter().map(|name| package_file(package, &format!("{folder}{name}"))).collect()
}
