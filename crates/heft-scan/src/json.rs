//! JSON output for the browser prototype.
//!
//! Keys are one letter because a home folder can have millions of entries:
//! `n` name, `k` kind (`d`, `f`, `l` symlink, `o` other), `s` disk bytes,
//! `a` apparent bytes, `f` file count (directories only), `m` mtime in Unix
//! seconds, `u` unreadable, `x` mount point, `c` children (largest first).
//! Names that aren't valid UTF-8 are converted lossily. The document also
//! lists the machine's disks, so the app can offer them.

use std::io::{self, Write};
use std::path::Path;

use serde::ser::{Serialize, SerializeMap, Serializer};

use crate::{Disk, Kind, Node};

pub const FORMAT_VERSION: u32 = 1;

pub fn write_json(
    out: impl Write,
    root: &Path,
    scanned_at: i64,
    tree: &Node,
    disks: &[Disk],
) -> io::Result<()> {
    let doc = Document {
        root,
        scanned_at,
        tree,
        disks,
    };
    serde_json::to_writer(out, &doc).map_err(io::Error::other)
}

struct Document<'a> {
    root: &'a Path,
    scanned_at: i64,
    tree: &'a Node,
    disks: &'a [Disk],
}

impl Serialize for Document<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(5))?;
        map.serialize_entry("version", &FORMAT_VERSION)?;
        map.serialize_entry("root", &self.root.to_string_lossy())?;
        map.serialize_entry("scanned_at", &self.scanned_at)?;
        map.serialize_entry("disks", self.disks)?;
        map.serialize_entry("tree", self.tree)?;
        map.end()
    }
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        map.serialize_entry("n", &self.name.to_string_lossy())?;
        let kind = match self.kind {
            Kind::Dir => "d",
            Kind::File => "f",
            Kind::Symlink => "l",
            Kind::Other => "o",
        };
        map.serialize_entry("k", kind)?;
        map.serialize_entry("s", &self.disk)?;
        map.serialize_entry("a", &self.apparent)?;
        if self.kind == Kind::Dir {
            map.serialize_entry("f", &self.files)?;
        }
        map.serialize_entry("m", &self.mtime)?;
        if self.unreadable {
            map.serialize_entry("u", &1)?;
        }
        if self.mount_point {
            map.serialize_entry("x", &1)?;
        }
        if !self.children.is_empty() {
            map.serialize_entry("c", &self.children)?;
        }
        map.end()
    }
}

impl Serialize for Disk {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(5))?;
        map.serialize_entry("name", &self.name)?;
        map.serialize_entry("mount", &self.mount.to_string_lossy())?;
        map.serialize_entry("fs", &self.fs)?;
        map.serialize_entry("total", &self.total)?;
        map.serialize_entry("used", &self.used)?;
        map.end()
    }
}
