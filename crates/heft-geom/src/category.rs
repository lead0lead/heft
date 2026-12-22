//! What kind of data takes up the space. Files are sorted into a few
//! categories by extension, or by living inside a cache or the trash.

use heft_scan::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Video,
    Images,
    Audio,
    Documents,
    Archives,
    Apps,
    Cache,
    Trash,
    Other,
}

impl Category {
    pub const ALL: [Category; 9] = [
        Category::Video,
        Category::Images,
        Category::Audio,
        Category::Documents,
        Category::Archives,
        Category::Apps,
        Category::Cache,
        Category::Trash,
        Category::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Video => "Video",
            Category::Images => "Images",
            Category::Audio => "Audio",
            Category::Documents => "Documents",
            Category::Archives => "Archives & disk images",
            Category::Apps => "Apps, games & code",
            Category::Cache => "Caches",
            Category::Trash => "Trash",
            Category::Other => "Other",
        }
    }

    /// Its name in theme files.
    pub fn key(self) -> &'static str {
        match self {
            Category::Video => "video",
            Category::Images => "images",
            Category::Audio => "audio",
            Category::Documents => "documents",
            Category::Archives => "archives",
            Category::Apps => "apps",
            Category::Cache => "cache",
            Category::Trash => "trash",
            Category::Other => "other",
        }
    }

    /// Lowercased on the stack: this runs once per file, over a million
    /// times for a big home folder. No known extension is longer than 8.
    fn of_extension_any_case(ext: &str) -> Category {
        #[cfg(target_os = "macos")]
        if let Some(category) = crate::mac::of_extension(ext) {
            return category;
        }
        let mut buf = [0u8; 8];
        let Some(lower) = buf.get_mut(..ext.len()) else {
            return Category::Other;
        };
        lower.copy_from_slice(ext.as_bytes());
        lower.make_ascii_lowercase();
        // Lowercasing ASCII bytes keeps valid UTF-8 valid.
        Category::of_extension(std::str::from_utf8(lower).unwrap())
    }

    fn of_extension(ext: &str) -> Category {
        match ext {
            "mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v" | "wmv" | "flv" | "mpg" | "mpeg" => {
                Category::Video
            }
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "heif" | "avif" | "raw" | "cr2"
            | "cr3" | "nef" | "arw" | "dng" | "tif" | "tiff" | "bmp" | "svg" | "psd" | "xcf"
            | "kra" => Category::Images,
            "mp3" | "flac" | "wav" | "ogg" | "oga" | "opus" | "m4a" | "aac" | "wma" | "aiff" => {
                Category::Audio
            }
            "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "xls" | "xlsx" | "ods"
            | "csv" | "ppt" | "pptx" | "odp" | "epub" | "tex" | "ipynb" | "parquet" => {
                Category::Documents
            }
            "zip" | "tar" | "gz" | "tgz" | "xz" | "zst" | "bz2" | "7z" | "rar" | "iso" | "img"
            | "dmg" | "vdi" | "vmdk" | "qcow2" | "vhd" | "vhdx" | "deb" | "rpm" | "appimage" => {
                Category::Archives
            }
            "pak" | "so" | "dll" | "exe" | "bin" | "jar" | "class" | "o" | "a" | "wasm" | "js"
            | "mjs" | "ts" | "tsx" | "css" | "py" | "pyc" | "rs" | "go" | "c" | "h" | "cpp"
            | "ctex" | "foz" | "godot" | "map" | "json" => Category::Apps,
            _ => Category::Other,
        }
    }
}

const CACHE_DIRS: [&str; 7] = [
    ".cache",
    "cache",
    "cache2",
    "Cache",
    "caches",
    "shadercache",
    "thumbnails",
];

/// Whether a file lives in a cache or the trash, which decides its
/// category whatever its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategoryContext {
    Plain,
    Cache,
    Trash,
}

impl CategoryContext {
    /// The context for an entry's own children.
    pub fn inside(self, name: &str, kind: Kind) -> CategoryContext {
        if self != CategoryContext::Plain || kind != Kind::Dir {
            return self;
        }
        #[cfg(target_os = "macos")]
        if let Some(context) = crate::mac::context(name) {
            return context;
        }
        if name == "Trash" {
            CategoryContext::Trash
        } else if CACHE_DIRS.contains(&name) {
            CategoryContext::Cache
        } else {
            CategoryContext::Plain
        }
    }

    pub fn categorize(self, file_name: &str) -> Category {
        match self {
            CategoryContext::Cache => Category::Cache,
            CategoryContext::Trash => Category::Trash,
            CategoryContext::Plain => match file_name.rfind('.') {
                Some(dot) if dot > 0 => Category::of_extension_any_case(&file_name[dot + 1..]),
                _ => Category::Other,
            },
        }
    }
}

/// Bytes on disk per category.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Breakdown([u64; 9]);

impl Breakdown {
    pub fn add(&mut self, c: Category, bytes: u64) {
        self.0[c as usize] += bytes;
    }

    pub fn merge(&mut self, other: &Breakdown) {
        for (a, b) in self.0.iter_mut().zip(other.0) {
            *a += b;
        }
    }

    pub fn get(&self, c: Category) -> u64 {
        self.0[c as usize]
    }

    pub fn total(&self) -> u64 {
        self.0.iter().sum()
    }

    pub fn dominant(&self) -> (Category, f64) {
        let total = self.total();
        let best = Category::ALL
            .into_iter()
            .max_by_key(|&c| (self.get(c), std::cmp::Reverse(c as usize)))
            .unwrap();
        (
            best,
            if total > 0 {
                self.get(best) as f64 / total as f64
            } else {
                0.0
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_files_by_extension_and_place() {
        let plain = CategoryContext::Plain;
        assert_eq!(plain.categorize("trip.MP4"), Category::Video);
        assert_eq!(plain.categorize("disk.iso"), Category::Archives);
        assert_eq!(plain.categorize("README"), Category::Other);
        assert_eq!(plain.categorize(".bashrc"), Category::Other);
        let cache = plain.inside(".cache", Kind::Dir);
        assert_eq!(cache.categorize("thumb.png"), Category::Cache);
        // Once inside a cache, a "Trash" folder in it is still cache.
        assert_eq!(cache.inside("Trash", Kind::Dir), CategoryContext::Cache);
        assert_eq!(
            plain.inside("Trash", Kind::Dir).categorize("movie.mkv"),
            Category::Trash
        );
    }

    #[test]
    fn dominant_picks_the_largest_share() {
        let mut b = Breakdown::default();
        b.add(Category::Video, 800);
        b.add(Category::Documents, 10);
        let (c, share) = b.dominant();
        assert_eq!(c, Category::Video);
        assert!((share - 800.0 / 810.0).abs() < 1e-12);
    }
}
