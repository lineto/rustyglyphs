//! The names that differ between the versions of the format.

use crate::plist::Node;
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Version {
    Two,
    Three,
    Four,
}

impl Version {
    pub fn of(root: &Node) -> Result<Self, Error> {
        match root.text(".formatVersion") {
            // Version 2 does not name itself.
            None | Some("2") => Ok(Version::Two),
            Some("3") => Ok(Version::Three),
            Some("4") => Ok(Version::Four),
            Some(other) => Err(Error::Version(other.to_owned())),
        }
    }

    fn pick(self, two: &'static str, later: &'static str) -> &'static str {
        if self == Version::Two { two } else { later }
    }

    pub fn kerning(self) -> &'static str {
        self.pick("kerning", "kerningLTR")
    }

    pub fn left_group(self) -> &'static str {
        self.pick("leftKerningGroup", "kernLeft")
    }

    pub fn right_group(self) -> &'static str {
        self.pick("rightKerningGroup", "kernRight")
    }

    pub fn position(self) -> &'static str {
        self.pick("position", "pos")
    }

    pub fn guides(self) -> &'static str {
        self.pick("guideLines", "guides")
    }

    /// The key of a component that names its glyph.
    pub fn component(self) -> &'static str {
        self.pick("name", "ref")
    }

    pub fn linked_metrics(self) -> [&'static str; 3] {
        match self {
            Version::Two => ["leftMetricsKey", "rightMetricsKey", "widthMetricsKey"],
            _ => ["metricLeft", "metricRight", "metricWidth"],
        }
    }
}
