use std::collections::HashSet;
use std::path::Path;

use heft_scan::{Kind, Node, write_json};

use super::rng::{civil_from_days, days_from_civil};
use super::*;

fn json(tree: &Node) -> Vec<u8> {
    let mut out = Vec::new();
    write_json(&mut out, Path::new(ROOT), SCANNED_AT, tree, &disks(tree)).unwrap();
    out
}

fn find<'a>(node: &'a Node, path: &str) -> &'a Node {
    path.split('/').fold(node, |node, name| {
        node.children
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no {name} in {path}"))
    })
}

fn walk(node: &Node, visit: &mut impl FnMut(&Node)) {
    visit(node);
    for child in &node.children {
        walk(child, visit);
    }
}

#[test]
fn same_seed_same_tree() {
    assert_eq!(json(&home(7, 1.0)), json(&home(7, 1.0)));
}

#[test]
fn different_seeds_differ() {
    assert_ne!(json(&home(1, 1.0)), json(&home(2, 1.0)));
}

#[test]
fn looks_like_a_home_folder() {
    let tree = home(1, 1.0);
    assert!(
        (100e9..400e9).contains(&(tree.disk as f64)),
        "{}",
        tree.disk
    );
    assert!((10_000..40_000).contains(&tree.files), "{}", tree.files);

    let vdi = find(&tree, "VirtualBox VMs/Windows 11/Windows 11.vdi");
    assert!(vdi.disk > 30_000_000_000);
    let largest_folder = &tree.children[0];
    assert!(
        [".local", "VirtualBox VMs", "Pictures", "Videos"]
            .contains(&largest_folder.name.to_str().unwrap()),
        "{:?}",
        largest_folder.name
    );
    find(&tree, ".cache/thumbnails/large");
    find(&tree, "Projects/portfolio-site/node_modules");
}

#[test]
fn scale_changes_the_number_of_entries() {
    let small = home(1, 0.25).files;
    let large = home(1, 4.0).files;
    assert!(large > small * 8, "{small} vs {large}");
}

#[test]
fn names_are_unique_within_each_folder() {
    walk(&home(3, 2.0), &mut |dir| {
        let mut seen = HashSet::new();
        for child in &dir.children {
            assert!(
                seen.insert(&child.name),
                "{:?} twice in {:?}",
                child.name,
                dir.name
            );
        }
    });
}

#[test]
fn totals_are_consistent_and_nothing_is_in_the_future() {
    walk(&home(4, 1.0), &mut |node| {
        assert!(node.mtime <= SCANNED_AT, "{:?}", node.name);
        if node.kind == Kind::Dir {
            let sum: u64 = node.children.iter().map(|c| c.disk).sum();
            assert_eq!(node.disk, sum + 4096);
            assert!(node.children.windows(2).all(|w| w[0].disk >= w[1].disk));
        }
    });
}

#[test]
fn photos_are_filed_under_their_own_month() {
    let tree = home(5, 1.0);
    let camera = find(&tree, "Pictures/Camera");
    for year in &camera.children {
        for month in &year.children {
            let prefix = month.name.to_str().unwrap().replace('-', "");
            for photo in &month.children {
                let name = photo.name.to_str().unwrap();
                assert_eq!(&name[4..10], prefix, "{name} in {prefix}");
            }
        }
    }
}

#[test]
fn calendar_conversion_round_trips() {
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(days_from_civil(2026, 12, 1) * 86_400, SCANNED_AT);
    for days in (-1000..30_000).step_by(37) {
        let (y, m, d) = civil_from_days(days);
        assert_eq!(days_from_civil(y, m, d), days);
    }
}
