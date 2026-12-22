//! The file types and folders only a Mac has. Bundles (an app, a photo
//! library) come here as single files, named by their extension.

use crate::category::{Category, CategoryContext};

/// The longest extension below.
const LONGEST: usize = 13;

pub fn of_extension(ext: &str) -> Option<Category> {
    let mut buf = [0u8; LONGEST];
    let lower = buf.get_mut(..ext.len())?;
    lower.copy_from_slice(ext.as_bytes());
    lower.make_ascii_lowercase();
    Some(match &*lower {
        b"fcpbundle" | b"imovielibrary" | b"tvlibrary" | b"theater" => Category::Video,
        b"photoslibrary" | b"aplibrary" | b"lrdata" | b"lrlibrary" | b"icns" => Category::Images,
        b"musiclibrary" | b"logicx" | b"band" | b"caf" | b"aif" => Category::Audio,
        b"pages" | b"numbers" | b"key" | b"rtfd" => Category::Documents,
        b"pkg" | b"mpkg" | b"xip" | b"ipsw" | b"sparseimage" | b"sparsebundle" | b"utm"
        | b"pvm" | b"vmwarevm" => Category::Archives,
        b"app" | b"dylib" | b"framework" | b"bundle" | b"plugin" | b"kext" | b"component"
        | b"vst" | b"vst3" | b"saver" | b"prefpane" | b"swift" | b"xcarchive" | b"car" => {
            Category::Apps
        }
        _ => return None,
    })
}

pub fn context(folder: &str) -> Option<CategoryContext> {
    match folder {
        ".Trash" | ".Trashes" => Some(CategoryContext::Trash),
        "Caches" => Some(CategoryContext::Cache),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use heft_scan::Kind;

    #[test]
    fn knows_bundles_and_mac_folders() {
        let plain = CategoryContext::Plain;
        assert_eq!(plain.categorize("Safari.app"), Category::Apps);
        assert_eq!(
            plain.categorize("Photos Library.photoslibrary"),
            Category::Images
        );
        assert_eq!(plain.categorize("trip.MOV"), Category::Video);
        let caches = plain.inside("Caches", Kind::Dir);
        assert_eq!(caches.categorize("a.png"), Category::Cache);
        let trash = plain.inside(".Trash", Kind::Dir);
        assert_eq!(trash.categorize("a.png"), Category::Trash);
    }
}
