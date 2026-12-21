use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use super::*;

fn write_file(path: &Path, len: usize) {
    File::create(path)
        .unwrap()
        .write_all(&vec![7u8; len])
        .unwrap();
}

fn child<'a>(node: &'a Node, name: &str) -> &'a Node {
    node.children
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no child named {name}"))
}

#[test]
fn sizes_add_up_through_the_tree() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("a/b")).unwrap();
    write_file(&tmp.path().join("a/one"), 10_000);
    write_file(&tmp.path().join("a/b/two"), 50_000);
    write_file(&tmp.path().join("three"), 1);

    let root = scan(tmp.path(), Options::default()).unwrap();

    let a = child(&root, "a");
    let b = child(a, "b");
    assert_eq!(child(b, "two").apparent, 50_000);
    assert_eq!(root.files, 3);
    assert_eq!(root.dirs(), 3);
    for dir in [&root, a, b] {
        let sum: u64 = dir.children.iter().map(|c| c.disk).sum();
        // tmpfs directories use no blocks, so this can't be a strict >.
        assert!(dir.disk >= sum);
    }
    assert_eq!(
        root.apparent, 60_001,
        "directories add nothing to apparent size"
    );
}

#[test]
fn children_are_sorted_largest_first() {
    let tmp = tempfile::tempdir().unwrap();
    write_file(&tmp.path().join("small"), 100);
    write_file(&tmp.path().join("large"), 200_000);
    write_file(&tmp.path().join("medium"), 20_000);

    let root = scan(tmp.path(), Options::default()).unwrap();

    let names: Vec<_> = root
        .children
        .iter()
        .map(|c| c.name.to_str().unwrap())
        .collect();
    assert_eq!(names, ["large", "medium", "small"]);
}

#[test]
fn hard_links_are_counted_once() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("x")).unwrap();
    fs::create_dir(tmp.path().join("y")).unwrap();
    write_file(&tmp.path().join("x/data"), 100_000);
    fs::hard_link(tmp.path().join("x/data"), tmp.path().join("y/data")).unwrap();

    let root = scan(tmp.path(), Options::default()).unwrap();

    let counted =
        child(child(&root, "x"), "data").apparent + child(child(&root, "y"), "data").apparent;
    assert_eq!(counted, 100_000);
    assert_eq!(root.files, 2, "both names are still listed");
}

#[test]
fn symlinks_are_not_followed() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("big")).unwrap();
    write_file(&tmp.path().join("big/data"), 100_000);
    fs::create_dir(tmp.path().join("links")).unwrap();
    symlink(tmp.path().join("big"), tmp.path().join("links/to-big")).unwrap();

    let root = scan(tmp.path(), Options::default()).unwrap();

    let link = child(child(&root, "links"), "to-big");
    assert_eq!(link.kind, Kind::Symlink);
    assert!(link.children.is_empty());
    assert!(child(&root, "links").apparent < 100_000);
}

#[test]
fn sparse_files_report_allocated_size() {
    let tmp = tempfile::tempdir().unwrap();
    let file = File::create(tmp.path().join("sparse")).unwrap();
    file.set_len(1 << 30).unwrap();

    let root = scan(tmp.path(), Options::default()).unwrap();

    let sparse = child(&root, "sparse");
    assert_eq!(sparse.apparent, 1 << 30);
    assert!(sparse.disk < 1 << 20);
}

#[test]
fn unreadable_directories_are_flagged_not_fatal() {
    let tmp = tempfile::tempdir().unwrap();
    let locked = tmp.path().join("locked");
    fs::create_dir(&locked).unwrap();
    write_file(&locked.join("hidden"), 1000);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&locked).is_ok() {
        // Running as root: permissions don't apply.
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }

    let root = scan(tmp.path(), Options::default());

    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    let root = root.unwrap();
    let locked = child(&root, "locked");
    assert!(locked.unreadable);
    assert!(locked.children.is_empty());
    assert_eq!(root.unreadable_dirs(), 1);
}

#[test]
fn scanning_a_file_gives_a_single_leaf() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("lonely");
    write_file(&path, 5000);

    let node = scan(&path, Options::default()).unwrap();

    assert_eq!(node.kind, Kind::File);
    assert_eq!(node.apparent, 5000);
}

#[test]
fn json_uses_the_short_keys() {
    let tmp = tempfile::tempdir().unwrap();
    write_file(&tmp.path().join("f"), 10);
    let root = scan(tmp.path(), Options::default()).unwrap();

    let mut out = Vec::new();
    write_json(&mut out, tmp.path(), 0, &root, &[]).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&out).unwrap();

    assert_eq!(doc["version"], 1);
    let file = &doc["tree"]["c"][0];
    assert_eq!(file["n"], "f");
    assert_eq!(file["k"], "f");
    assert_eq!(file["a"], 10);
    assert!(file.get("c").is_none());
    assert!(
        file.get("f").is_none(),
        "file counts are only written for directories"
    );
}
