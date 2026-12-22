//! Walks a directory tree and records how much disk space each entry uses.

mod disks;
mod json;

pub use disks::{Disk, list_disks};
pub use json::{Saved, read_json, write_json};

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    Symlink,
    Other,
}

#[derive(Clone, Debug)]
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

/// Like `scan`, but also hands `progress` a snapshot of what has been
/// found so far, now and then while it runs. Snapshots are whole trees
/// with sizes and order worked out, like the final one. Taking one costs
/// about as much as copying the tree, so the gap after each is at least
/// twice what it took, and the scan itself keeps most of the time.
pub fn scan_live(
    root: &Path,
    options: Options,
    mut progress: impl FnMut(Node),
) -> io::Result<Node> {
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
    let top = OnceLock::new();
    let (done, finished) = channel();
    std::thread::scope(|s| {
        let worker = s.spawn(|| {
            let root = scanner.growing(root, name, &meta, 0, None, &top);
            let mut node = root.lock().unwrap().node.take().unwrap();
            node.finish();
            let _ = done.send(());
            node
        });
        let mut gap = MIN_GAP;
        while let Err(RecvTimeoutError::Timeout) = finished.recv_timeout(gap) {
            let started = Instant::now();
            if let Some(tree) = top.get().and_then(|g| snapshot(g)) {
                progress(tree);
            }
            gap = (started.elapsed() * 2).max(MIN_GAP);
        }
        Ok(worker.join().unwrap())
    })
}

const MIN_GAP: Duration = Duration::from_millis(250);

/// How many levels of folders show up in snapshots while still being
/// scanned: the root, its folders and theirs. Deeper ones appear once done.
const LIVE_DEPTH: usize = 3;

/// A folder still being scanned: its files and finished subfolders so far
/// (not yet added up), and its subfolders still being scanned.
struct Growing {
    /// Taken out once it's done.
    node: Option<Node>,
    running: Vec<Arc<Mutex<Growing>>>,
}

/// A copy of a growing folder as it stands. Locks go from a folder to its
/// subfolders, the same order the scan takes them in, so they can't deadlock.
fn snapshot(growing: &Mutex<Growing>) -> Option<Node> {
    let g = growing.lock().unwrap();
    let mut node = g.node.as_ref()?.clone();
    node.children
        .extend(g.running.iter().filter_map(|r| snapshot(r)));
    node.finish();
    Some(node)
}

type Subdir = (PathBuf, OsString, Metadata);

struct Scanner {
    options: Options,
    root_dev: u64,
    /// (device, inode) of files with more than one hard link, so each is
    /// counted only the first time it is found.
    seen_links: Mutex<HashSet<(u64, u64)>>,
}

impl Scanner {
    fn dir(&self, path: &Path, name: OsString, meta: &Metadata) -> Node {
        let (mut node, subdirs) = self.list(path, name, meta);
        let subdirs: Vec<Node> = subdirs
            .into_par_iter()
            .map(|(path, name, meta)| self.dir(&path, name, &meta))
            .collect();
        node.children.extend(subdirs);
        node.finish();
        node
    }

    /// Scans a folder the way `dir` does, but where snapshots can see it:
    /// registered with its parent (or as the root) while it runs, its
    /// finished subfolders added as they come in.
    fn growing(
        &self,
        path: &Path,
        name: OsString,
        meta: &Metadata,
        depth: usize,
        parent: Option<&Arc<Mutex<Growing>>>,
        top: &OnceLock<Arc<Mutex<Growing>>>,
    ) -> Arc<Mutex<Growing>> {
        let (node, subdirs) = self.list(path, name, meta);
        let me = Arc::new(Mutex::new(Growing {
            node: Some(node),
            running: Vec::new(),
        }));
        match parent {
            Some(p) => p.lock().unwrap().running.push(Arc::clone(&me)),
            None => drop(top.set(Arc::clone(&me))),
        }
        subdirs.into_par_iter().for_each(|(path, name, meta)| {
            if depth + 1 < LIVE_DEPTH {
                let child = self.growing(&path, name, &meta, depth + 1, Some(&me), top);
                // Moved from running to done in one step, so a snapshot
                // sees it once, either way.
                let mut g = me.lock().unwrap();
                g.running.retain(|r| !Arc::ptr_eq(r, &child));
                let mut node = child.lock().unwrap().node.take().unwrap();
                node.finish();
                g.node.as_mut().unwrap().children.push(node);
            } else {
                let node = self.dir(&path, name, &meta);
                me.lock()
                    .unwrap()
                    .node
                    .as_mut()
                    .unwrap()
                    .children
                    .push(node);
            }
        });
        me
    }

    /// A folder's own entry with its files (and mount points) as children,
    /// and its subfolders still to scan.
    fn list(&self, path: &Path, name: OsString, meta: &Metadata) -> (Node, Vec<Subdir>) {
        let mut node = Node::new(name, Kind::Dir, meta);
        let entries = match fs::read_dir(path) {
            Ok(entries) => entries,
            Err(_) => {
                node.unreadable = true;
                return (node, Vec::new());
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
                // The data volume is already in /Users, /Applications and
                // the rest, as firmlinks, and shows up once more here.
                #[cfg(target_os = "macos")]
                if entry.path() == Path::new("/System/Volumes/Data") {
                    continue;
                }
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
        (node, subdirs)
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
