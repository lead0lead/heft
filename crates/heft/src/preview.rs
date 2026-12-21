//! Preview images for the panel: the desktop's own cached thumbnail when
//! there is one, else the image itself for common formats, shrunk to fit.

use std::path::{Path, PathBuf};

use eframe::egui::ColorImage;
use image::{DynamicImage, ImageDecoder, ImageReader};
use md5::{Digest, Md5};

use crate::desktop::file_uri;

/// Images bigger than this aren't decoded just for a preview.
const MAX_FILE: u64 = 25_000_000;

const IMAGE_TYPES: &[&str] = &["jpg", "jpeg", "png", "webp", "gif"];

/// A preview no larger than `max` pixels either way, if there is one.
pub fn load(path: &Path, max: u32) -> Option<ColorImage> {
    let image = match cached_thumbnail(path) {
        Some(thumb) => ImageReader::open(thumb).ok()?.decode().ok()?,
        None => decode(path)?,
    };
    let image = image.thumbnail(max, max).into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

/// An image file itself, turned the way the camera says it was held.
fn decode(path: &Path) -> Option<DynamicImage> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    if !IMAGE_TYPES.contains(&ext.as_str()) || std::fs::metadata(path).ok()?.len() > MAX_FILE {
        return None;
    }
    let mut decoder = ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    Some(image)
}

/// The freedesktop thumbnail cache names a thumbnail after the MD5 of the
/// file's URI, in a folder per size. File managers fill it as you browse,
/// so most photos, videos and PDFs someone has looked at already have one.
fn cached_thumbnail(path: &Path) -> Option<PathBuf> {
    let name = format!("{:x}.png", Md5::digest(file_uri(path).as_bytes()));
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|h| h.join(".cache")))?;
    ["xx-large", "x-large", "large", "normal"]
        .iter()
        .map(|size| cache.join("thumbnails").join(size).join(&name))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_thumbnails_by_the_md5_of_the_uri() {
        // The example from the freedesktop thumbnail spec.
        let digest = Md5::digest(b"file:///home/jens/photos/me.png");
        assert_eq!(format!("{digest:x}"), "c6ee772d9e49320e97ec29a7eb5b1697");
    }

    #[test]
    fn shrinks_an_image_to_fit() {
        let dir = std::env::temp_dir().join(format!("heft-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("wide.png");
        image::RgbaImage::new(800, 200).save(&file).unwrap();
        let preview = load(&file, 400).unwrap();
        assert_eq!(preview.resolution(), [400, 100]);
        assert!(load(&dir.join("notes.txt"), 400).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
