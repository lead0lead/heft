//! Walks a directory tree and records how much disk space each entry uses.

mod disks;
mod json;

pub use disks::{Disk, list_disks};
pub use json::write_json;

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Mutex;

use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    Symlink,
    Other,
}

#[derive(Debug)]
pub struct Node {
    pub name: OsString,
    pub kind: Kind,
    /// Allocated bytes (`st_blocks * 512`), including all descendants.
    pub disk: u64,
    /// Sum of file lengths below and including this entry. Directory entries
    /// themselves count as zero, as in `du --apparent-size` since coreutils 9.
    pub apparent: u64,
    /// Number of non-directory entries below this one.
    pub files: u64,
    pub mtime: i64,
    /// Some entries in this directory could not be read, so its sizes are
    /// lower bounds.
    pub unreadable: bool,
    /// A directory on another filesystem; it was not descended into.
    pub mount_point: bool,
    /// Sorted by `disk`, largest first.
    pub children: Vec<Node>,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub one_file_system: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            one_file_system: true,
        }
    }
}

pub fn scan(root: &Path, options: Options) -> io::Result<Node> {
    let meta = fs::metadata(root)?;
    let name = root
        .file_name()
        .map(OsString::from)
        .unwrap_or_else(|| root.as_os_str().to_owned());
    if !meta.is_dir() {
        return Ok(Node::leaf(name, &meta, true));
    }
    let scanner = Scanner {
        options,
        root_dev: meta.dev(),
        seen_links: Mutex::new(HashSet::new()),
    };
    Ok(scanner.dir(root, name, &meta))
}

struct Scanner {
    options: Options,
    root_dev: u64,
    /// (device, inode) of files with more than one hard link, so each is
    /// counted only the first time it is found.
    seen_links: Mutex<HashSet<(u64, u64)>>,
}

impl Scanner {
    fn dir(&self, path: &Path, name: OsString, meta: &Metadata) -> Node {
        let mut node = Node::new(name, Kind::Dir, meta);
        let entries = match fs::read_dir(path) {
            Ok(entries) => entries,
            Err(_) => {
                node.unreadable = true;
                return node;
            }
        };

        let mut subdirs = Vec::new();
        for entry in entries {
            // DirEntry::metadata is an lstat relative to the open directory,
            // so symlinks are recorded, not followed.
            let Ok((entry, meta)) = entry.and_then(|e| e.metadata().map(|m| (e, m))) else {
                node.unreadable = true;
                continue;
            };
            if meta.is_dir() {
                if self.options.one_file_system && meta.dev() != self.root_dev {
                    let mut mount = Node::new(entry.file_name(), Kind::Dir, &meta);
                    mount.disk = 0;
                    mount.mount_point = true;
                    node.children.push(mount);
                } else {
                    subdirs.push((entry.path(), entry.file_name(), meta));
                }
            } else {
                let first = meta.nlink() <= 1
                    || self
                        .seen_links
                        .lock()
                        .unwrap()
                        .insert((meta.dev(), meta.ino()));
                node.children
                    .push(Node::leaf(entry.file_name(), &meta, first));
            }
        }

        let subdirs: Vec<Node> = subdirs
            .into_par_iter()
            .map(|(path, name, meta)| self.dir(&path, name, &meta))
            .collect();
        node.children.extend(subdirs);
        node.finish();
        node
    }
}

impl Node {
    fn new(name: OsString, kind: Kind, meta: &Metadata) -> Node {
        Node {
            name,
            kind,
            disk: meta.blocks() * 512,
            apparent: if kind == Kind::Dir { 0 } else { meta.len() },
            files: 0,
            mtime: meta.mtime(),
            unreadable: false,
            mount_point: false,
            children: Vec::new(),
        }
    }

    fn leaf(name: OsString, meta: &Metadata, count_size: bool) -> Node {
        let ft = meta.file_type();
        let kind = if ft.is_file() {
            Kind::File
        } else if ft.is_symlink() {
            Kind::Symlink
        } else {
            Kind::Other
        };
        let mut node = Node::new(name, kind, meta);
        node.files = 1;
        if !count_size {
            node.disk = 0;
            node.apparent = 0;
        }
        node
    }

    /// A file that was not read from disk, for made-up trees. Its disk size
    /// is its length rounded up to 4 KiB blocks, as on ext4.
    pub fn synthetic_file(name: impl Into<OsString>, len: u64, mtime: i64) -> Node {
        Node {
            name: name.into(),
            kind: Kind::File,
            disk: len.div_ceil(4096) * 4096,
            apparent: len,
            files: 1,
            mtime,
            unreadable: false,
            mount_point: false,
            children: Vec::new(),
        }
    }

    /// A directory that was not read from disk. Totals and order are
    /// computed from `children`, as for a scanned directory.
    pub fn synthetic_dir(name: impl Into<OsString>, mtime: i64, children: Vec<Node>) -> Node {
        let mut node = Node {
            name: name.into(),
            kind: Kind::Dir,
            disk: 4096,
            apparent: 0,
            files: 0,
            mtime,
            unreadable: false,
            mount_point: false,
            children,
        };
        node.finish();
        node
    }

    fn finish(&mut self) {
        for child in &self.children {
            self.disk += child.disk;
            self.apparent += child.apparent;
            self.files += child.files;
        }
        self.children
            .sort_unstable_by(|a, b| b.disk.cmp(&a.disk).then_with(|| a.name.cmp(&b.name)));
    }

    pub fn dirs(&self) -> u64 {
        let own = u64::from(self.kind == Kind::Dir);
        own + self.children.iter().map(Node::dirs).sum::<u64>()
    }

    pub fn unreadable_dirs(&self) -> u64 {
        let own = u64::from(self.unreadable);
        own + self.children.iter().map(Node::unreadable_dirs).sum::<u64>()
    }
}

#[cfg(test)]
mod tests;
