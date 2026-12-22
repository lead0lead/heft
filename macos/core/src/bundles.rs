//! Bundles: folders the Finder shows as one file, such as apps and photo
//! libraries. The map does too, unless asked to look inside, by dropping
//! what's in them once it's been added up.

use heft_scan::{Kind, Node};

const BUNDLES: &[&str] = &[
    "app",
    "aplibrary",
    "band",
    "bundle",
    "component",
    "docset",
    "download",
    "fcpbundle",
    "framework",
    "imovielibrary",
    "kext",
    "key",
    "logicx",
    "lrdata",
    "lrlibrary",
    "mpkg",
    "musiclibrary",
    "numbers",
    "pages",
    "photoslibrary",
    "pkg",
    "plugin",
    "prefpane",
    "pvm",
    "rtfd",
    "saver",
    "sparsebundle",
    "theater",
    "tvlibrary",
    "utm",
    "vmwarevm",
    "vst",
    "vst3",
    "xcarchive",
];

fn is_bundle(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((stem, ext)) => {
            !stem.is_empty() && BUNDLES.iter().any(|b| b.eq_ignore_ascii_case(ext))
        }
        None => false,
    }
}

/// Turns bundles below a scanned folder into files. File counts above them
/// follow, so an app is one file wherever it's counted.
pub fn close(node: &mut Node) {
    for child in &mut node.children {
        if child.kind != Kind::Dir || child.mount_point {
            continue;
        }
        if child.name.to_str().is_some_and(is_bundle) {
            child.kind = Kind::File;
            child.files = 1;
            child.children = Vec::new();
        } else {
            close(child);
        }
    }
    node.files = node.children.iter().map(|c| c.files).sum();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_one_file_of_the_same_size() {
        let file = |name: &str| Node::synthetic_file(name, 5000, 0);
        let dir = |name: &str, kids| Node::synthetic_dir(name, 0, kids);
        let app = dir(
            "Maps.app",
            vec![dir("Contents", vec![file("a"), file("b")])],
        );
        let mut home = dir(
            "sam",
            vec![dir("Applications", vec![app]), file("note.txt")],
        );
        let size = home.disk;
        close(&mut home);
        assert_eq!((home.disk, home.files), (size, 2));
        let app = &home.children[0].children[0];
        assert_eq!((app.kind, app.children.len()), (Kind::File, 0));
        assert!(!is_bundle(".app") && !is_bundle("app") && is_bundle("X.APP"));
    }
}
