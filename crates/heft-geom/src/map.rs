//! The tree as a map in the hyperbolic plane: a sunburst in polar
//! coordinates around the root. A cell's angle is its share of its parent's
//! angle, and its children start where it ends. Unlike a flat sunburst, a
//! cell doesn't end at a fixed radius: it reaches outward until it's
//! `cell_width` across. Room grows exponentially with radius, so a 1%
//! folder needs only about ln 100 ≈ 4.6 units more than its parent to be as
//! wide, and everything, however small, gets a readable cell somewhere
//! further out.
//!
//! The tree is stored flat: every folder's children sit next to each other,
//! largest first, and parents come before their children. The layout is
//! worked out for the whole tree in one pass.

use std::collections::VecDeque;
use std::f64::consts::{PI, TAU};
use std::ops::Range;

use heft_scan::{Kind, Node};

use crate::category::{Breakdown, Category, CategoryContext};
use crate::hyper::Polar;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Hyperbolic radius of the root's disc.
    pub root_radius: f64,
    /// How wide (hyperbolic units) a cell gets before its children start.
    pub cell_width: f64,
    /// Shortest and longest a cell may reach outward.
    pub min_depth: f64,
    pub max_depth: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            root_radius: 0.9,
            cell_width: 1.6,
            min_depth: 0.8,
            max_depth: 7.0,
        }
    }
}

/// A change to the tree, see `Map::edited`.
pub enum Edit {
    /// A folder's fresh contents after a rescan.
    Replace(usize, Node),
    /// Gone to the trash.
    Remove(usize),
    /// Back from the trash, under this parent.
    Insert(usize, Node),
}

/// No parent: the root.
pub const NONE: u32 = u32::MAX;

#[derive(Debug)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// Bytes on disk, including everything below.
    pub size: u64,
    pub apparent: u64,
    /// Files below (a file counts itself).
    pub files: u64,
    pub mtime: i64,
    pub unreadable: bool,
    pub mount_point: bool,
    pub parent: u32,
    first_child: u32,
    child_count: u32,
    /// The cell: angles θ0..θ1 and radii ρ0..ρ1 around the root.
    pub t0: f64,
    pub t1: f64,
    pub r0: f64,
    pub r1: f64,
    /// For files, its category; for folders, index into `Map::breakdowns`.
    category: Category,
    breakdown: u32,
}

pub struct Map {
    pub entries: Vec<Entry>,
    breakdowns: Vec<Breakdown>,
    pub settings: Settings,
}

impl Map {
    pub fn from_scan(root: Node, settings: Settings) -> Map {
        let mut entries = Vec::new();
        // Breadth first, so each folder's children land side by side.
        let mut queue: VecDeque<(Node, u32, CategoryContext)> = VecDeque::new();
        queue.push_back((root, NONE, CategoryContext::Plain));
        while let Some((mut node, parent, context)) = queue.pop_front() {
            let index = entries.len() as u32;
            let children = std::mem::take(&mut node.children);
            // Names are almost always UTF-8 and then move over without a copy.
            let name = node
                .name
                .into_string()
                .unwrap_or_else(|name| name.to_string_lossy().into_owned());
            let context = context.inside(&name, node.kind);
            let category = if node.kind == Kind::Dir {
                Category::Other
            } else {
                context.categorize(&name)
            };
            entries.push(Entry {
                name,
                kind: node.kind,
                size: node.disk,
                apparent: node.apparent,
                files: node.files,
                mtime: node.mtime,
                unreadable: node.unreadable,
                mount_point: node.mount_point,
                parent,
                first_child: 0,
                child_count: children.len() as u32,
                t0: 0.0,
                t1: 0.0,
                r0: 0.0,
                r1: 0.0,
                category,
                breakdown: NONE,
            });
            for child in children {
                queue.push_back((child, index, context));
            }
        }
        // Children were queued in order right after their siblings' parents
        // were visited, so each folder's children are a contiguous run,
        // starting where the previous folder's ended.
        let mut next = 1u32;
        for e in &mut entries {
            e.first_child = next;
            next += e.child_count;
        }

        let mut map = Map {
            entries,
            breakdowns: Vec::new(),
            settings,
        };
        map.compute_breakdowns();
        map.layout(settings);
        map
    }

    pub fn root(&self) -> &Entry {
        &self.entries[0]
    }

    pub fn children(&self, i: usize) -> Range<usize> {
        let e = &self.entries[i];
        e.first_child as usize..(e.first_child + e.child_count) as usize
    }

    pub fn parent(&self, i: usize) -> Option<usize> {
        let p = self.entries[i].parent;
        (p != NONE).then_some(p as usize)
    }

    /// From the root down to `i`.
    pub fn path(&self, i: usize) -> Vec<usize> {
        let mut path = vec![i];
        while let Some(p) = self.parent(*path.last().unwrap()) {
            path.push(p);
        }
        path.reverse();
        path
    }

    /// Lays the map out again, for new settings.
    pub fn layout(&mut self, settings: Settings) {
        self.settings = settings;
        let root = &mut self.entries[0];
        root.t0 = -PI / 2.0;
        root.t1 = root.t0 + TAU;
        root.r0 = 0.0;
        root.r1 = settings.root_radius;
        // Parents come before their children, so one pass in order works.
        for i in 0..self.entries.len() {
            let range = self.children(i);
            if range.is_empty() {
                continue;
            }
            let (t0, t1, r1) = {
                let e = &self.entries[i];
                (e.t0, e.t1, e.r1)
            };
            let total: u64 = self.entries[range.clone()].iter().map(|c| c.size).sum();
            let count = range.len() as f64;
            let mut start = t0;
            for c in range {
                let share = if total > 0 {
                    self.entries[c].size as f64 / total as f64
                } else {
                    1.0 / count
                };
                let end = start + share * (t1 - t0);
                let width = end - start;
                // Out to where an arc of this angle is cell_width long: θ·sinh(ρ) = w.
                let wide = if width > 0.0 {
                    (settings.cell_width / width).asinh()
                } else {
                    0.0
                };
                let child = &mut self.entries[c];
                child.t0 = start;
                child.t1 = end;
                child.r0 = r1;
                child.r1 = (r1 + settings.min_depth)
                    .max(wide)
                    .min(r1 + settings.max_depth);
                start = end;
            }
        }
    }

    /// The deepest cell whose wedge contains a world point at or beyond its start.
    pub fn locate(&self, p: Polar) -> usize {
        let root = &self.entries[0];
        let theta = root.t0 + (p.theta - root.t0).rem_euclid(TAU);
        let mut i = 0;
        loop {
            let range = self.children(i);
            let kids = &self.entries[range.clone()];
            // Kids' angles increase, so binary search for the one containing theta.
            let k = kids.partition_point(|k| k.t1 <= theta);
            match kids.get(k) {
                Some(kid) if kid.t0 <= theta && p.rho >= kid.r0 => i = range.start + k,
                _ => return i,
            }
        }
    }

    /// Where the camera goes to look at a cell: near its outer end, where it's widest.
    pub fn anchor(&self, i: usize) -> Polar {
        if i == 0 {
            return crate::hyper::ORIGIN;
        }
        let e = &self.entries[i];
        Polar {
            rho: e.r1 - (0.7f64).min((e.r1 - e.r0) / 2.0),
            theta: (e.t0 + e.t1) / 2.0,
        }
    }

    /// Bytes per category below (or of) an entry.
    pub fn breakdown(&self, i: usize) -> Breakdown {
        let e = &self.entries[i];
        if e.breakdown != NONE {
            return self.breakdowns[e.breakdown as usize];
        }
        let mut b = Breakdown::default();
        if e.kind != Kind::Dir {
            b.add(e.category, e.size);
        }
        b
    }

    /// The category an entry mostly is, and what share of it.
    pub fn dominant(&self, i: usize) -> (Category, f64) {
        self.breakdown(i).dominant()
    }

    /// The names from the root down to `i` (the root's own name left out),
    /// to find the same item again in a fresh map.
    pub fn names(&self, i: usize) -> Vec<String> {
        self.path(i)[1..]
            .iter()
            .map(|&n| self.entries[n].name.clone())
            .collect()
    }

    /// Follows names down from the root as far as they still exist.
    pub fn find(&self, names: &[String]) -> usize {
        let mut i = 0;
        for name in names {
            match self.children(i).find(|&c| &self.entries[c].name == name) {
                Some(c) => i = c,
                None => break,
            }
        }
        i
    }

    /// The tree as the scanner's nodes again, with one change made: for a
    /// rescan (a folder's fresh contents), a move to the trash, or an undo.
    /// Folder sizes above the change are corrected on the way up. Build a
    /// new map from the result.
    pub fn edited(&self, edit: Edit) -> Node {
        let mut edit = Some(edit);
        self.rebuild(0, &mut edit)
            .expect("the root can't be removed")
    }

    /// One entry and everything below it as nodes (to keep a trashed item
    /// for an undo).
    pub fn subtree(&self, i: usize) -> Node {
        self.rebuild(i, &mut None).unwrap()
    }

    fn rebuild(&self, i: usize, edit: &mut Option<Edit>) -> Option<Node> {
        match edit {
            Some(Edit::Remove(r)) if *r == i => {
                *edit = None;
                return None;
            }
            Some(Edit::Replace(r, _)) if *r == i => {
                let Some(Edit::Replace(_, fresh)) = edit.take() else {
                    unreachable!()
                };
                return Some(fresh);
            }
            _ => {}
        }
        let e = &self.entries[i];
        let old_kids = self.children(i);
        let mut children: Vec<Node> = old_kids
            .clone()
            .filter_map(|c| self.rebuild(c, edit))
            .collect();
        if matches!(edit, Some(Edit::Insert(p, _)) if *p == i) {
            let Some(Edit::Insert(_, node)) = edit.take() else {
                unreachable!()
            };
            children.push(node);
        }
        children.sort_by(|a, b| b.disk.cmp(&a.disk).then_with(|| a.name.cmp(&b.name)));
        let (mut disk, mut apparent, mut files) = (e.size, e.apparent, e.files);
        if e.kind == Kind::Dir {
            // A folder's own blocks are what its size has beyond its children's.
            let old_disk: u64 = self.entries[old_kids.clone()].iter().map(|c| c.size).sum();
            let old_apparent: u64 = self.entries[old_kids].iter().map(|c| c.apparent).sum();
            disk = e.size - old_disk + children.iter().map(|c| c.disk).sum::<u64>();
            apparent = e.apparent - old_apparent + children.iter().map(|c| c.apparent).sum::<u64>();
            files = children.iter().map(|c| c.files).sum();
        }
        Some(Node {
            name: e.name.clone().into(),
            kind: e.kind,
            disk,
            apparent,
            files,
            mtime: e.mtime,
            unreadable: e.unreadable,
            mount_point: e.mount_point,
            children,
        })
    }

    fn compute_breakdowns(&mut self) {
        // Only folders get a breakdown; files add theirs straight into their
        // folder's, so there's no per-entry table (72 bytes each).
        let mut count = 0;
        for e in &mut self.entries {
            if e.kind == Kind::Dir {
                e.breakdown = count;
                count += 1;
            }
        }
        let mut sums = vec![Breakdown::default(); count as usize];
        // Children come after parents, so walking backwards finishes every
        // folder's children before the folder itself.
        for i in (1..self.entries.len()).rev() {
            let e = &self.entries[i];
            let p = self.entries[e.parent as usize].breakdown as usize;
            if e.kind == Kind::Dir {
                let b = sums[e.breakdown as usize];
                sums[p].merge(&b);
            } else {
                sums[p].add(e.category, e.size);
            }
        }
        self.breakdowns = sums;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hyper::distance;

    fn file(name: &str, size: u64) -> Node {
        Node::synthetic_file(name, size, 0)
    }

    fn dir(name: &str, children: Vec<Node>) -> Node {
        Node::synthetic_dir(name, 0, children)
    }

    #[test]
    fn cells_split_their_parent_and_start_where_it_ends() {
        let map = Map::from_scan(
            dir(
                "root",
                vec![
                    dir("big", vec![file("x", 600_000), file("y", 100_000)]),
                    file("mid", 250_000),
                    file("small", 50_000),
                ],
            ),
            Settings::default(),
        );
        let kids: Vec<&Entry> = map.children(0).map(|i| &map.entries[i]).collect();
        assert_eq!(
            kids.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(),
            ["big", "mid", "small"]
        );
        let total: u64 = kids.iter().map(|k| k.size).sum();
        for k in &kids {
            assert!(((k.t1 - k.t0) / TAU - k.size as f64 / total as f64).abs() < 1e-12);
            assert_eq!(k.r0, map.root().r1);
        }
        let small = kids[2];
        assert!(small.r1 > kids[1].r1, "a smaller share reaches further out");
        assert!(
            ((small.t1 - small.t0) * small.r1.sinh() - Settings::default().cell_width).abs() < 1e-9
        );
    }

    #[test]
    fn locate_finds_the_cell_at_each_cells_middle() {
        let tree = heft_fixture::home(3, 1.0);
        let map = Map::from_scan(tree, Settings::default());
        for i in (1..map.entries.len()).step_by(7) {
            let e = &map.entries[i];
            if e.t1 - e.t0 < 1e-12 {
                continue;
            }
            let mid = Polar {
                rho: (e.r0 + e.r1) / 2.0,
                theta: (e.t0 + e.t1) / 2.0,
            };
            assert_eq!(map.locate(mid), i, "{}", e.name);
        }
        assert_eq!(
            map.locate(Polar {
                rho: 0.1,
                theta: 2.0
            }),
            0
        );
    }

    #[test]
    fn children_are_contiguous_and_point_back() {
        let map = Map::from_scan(heft_fixture::home(1, 0.5), Settings::default());
        let mut seen = 1;
        for i in 0..map.entries.len() {
            for c in map.children(i) {
                assert_eq!(map.parent(c), Some(i));
                seen += 1;
            }
        }
        assert_eq!(seen, map.entries.len());
    }

    #[test]
    fn anchors_lie_inside_their_cells() {
        let map = Map::from_scan(heft_fixture::home(2, 0.5), Settings::default());
        for i in (1..map.entries.len()).step_by(11) {
            let e = &map.entries[i];
            if e.t1 - e.t0 < 1e-12 {
                continue;
            }
            assert_eq!(map.locate(map.anchor(i)), i);
        }
        assert_eq!(distance(map.anchor(0), crate::hyper::ORIGIN), 0.0);
    }

    #[test]
    fn removing_and_restoring_an_item_corrects_the_sizes_above() {
        let map = Map::from_scan(heft_fixture::home(5, 0.3), Settings::default());
        let pictures = map.find(&["Pictures".into()]);
        let camera = map.find(&["Pictures".into(), "Camera".into()]);
        let kept = map.subtree(camera);
        let lost = map.entries[camera].size;
        let without = Map::from_scan(map.edited(Edit::Remove(camera)), Settings::default());
        assert_eq!(without.root().size, map.root().size - lost);
        assert_eq!(
            without.root().files,
            map.root().files - map.entries[camera].files
        );
        let pictures_now = without.find(&["Pictures".into()]);
        assert_eq!(
            without.entries[pictures_now].size,
            map.entries[pictures].size - lost
        );
        let back = Map::from_scan(
            without.edited(Edit::Insert(pictures_now, kept)),
            Settings::default(),
        );
        assert_eq!(back.root().size, map.root().size);
        assert_eq!(back.entries.len(), map.entries.len());
        assert_eq!(
            back.find(&["Pictures".into(), "Camera".into()]),
            back.find(&back.names(camera))
        );
    }

    #[test]
    fn a_rescan_takes_the_fresh_contents() {
        let map = Map::from_scan(
            dir(
                "root",
                vec![dir("a", vec![file("a1", 300_000)]), file("b", 100_000)],
            ),
            Settings::default(),
        );
        let a = map.find(&["a".into()]);
        let fresh = dir("a", vec![file("a1", 300_000), file("a2", 900_000)]);
        let grown = Map::from_scan(map.edited(Edit::Replace(a, fresh)), Settings::default());
        // a2 takes 901,120 bytes on disk: 900,000 rounded up to 4 KiB blocks.
        assert_eq!(grown.root().size, map.root().size + 901_120);
        assert_eq!(grown.entries[grown.find(&["a".into()])].files, 2);
    }

    #[test]
    fn breakdowns_add_up_to_folder_sizes() {
        let map = Map::from_scan(heft_fixture::home(4, 0.5), Settings::default());
        for i in 0..map.entries.len() {
            if map.entries[i].kind == Kind::Dir {
                // A folder's own blocks aren't in any category.
                let files: u64 = map.breakdown(i).total();
                assert!(files <= map.entries[i].size);
            }
        }
        let (_, share) = map.dominant(0);
        assert!(share > 0.0 && share <= 1.0);
    }
}
