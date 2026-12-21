//! Colors, the same slots and defaults as the prototype's themes.ts. The
//! file-type colors were chosen by search so every pair stays apart for
//! color-blind readers too; see the prototype for the numbers.

use eframe::egui::Color32;
use heft_geom::Category;

#[derive(Clone, Debug)]
pub struct Theme {
    pub background: Color32,
    pub disk: Color32,
    pub rim: Color32,
    pub gap: Color32,
    pub root: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_on_dark: Color32,
    pub text_on_light: Color32,
    pub accent: Color32,
    /// Used and free space in the disk picker's rings, where no breakdown is known.
    pub used: Color32,
    pub free: Color32,
    /// How far folders are mixed toward the disk color: at least this, more for mixed contents.
    pub folder_tint: f32,
    pub categories: [Color32; 9],
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl Theme {
    pub fn light() -> Theme {
        Theme {
            background: hex(0xe9e6e0),
            disk: hex(0xf4f2ee),
            rim: hex(0xcfc9bd),
            gap: hex(0xf4f2ee),
            root: hex(0xfbfaf7),
            text: hex(0x1d1d24),
            text_muted: hex(0x6b6b75),
            text_on_dark: hex(0xffffff),
            text_on_light: hex(0x1d1d24),
            accent: hex(0x1d1d24),
            used: hex(0x9b958a),
            free: hex(0xe2ddd2),
            folder_tint: 0.2,
            categories: [
                hex(0x9d1135),
                hex(0xd79e08),
                hex(0xb472e1),
                hex(0x2c4eb7),
                hex(0x17b7ab),
                hex(0x308a14),
                hex(0x998d7e),
                hex(0x6b6b75),
                hex(0xbdb8ae),
            ],
        }
    }

    pub fn dark() -> Theme {
        Theme {
            background: hex(0x111111),
            disk: hex(0x1a1a19),
            rim: hex(0x34332f),
            gap: hex(0x1a1a19),
            root: hex(0x2a2926),
            text: hex(0xf0efec),
            text_muted: hex(0xa19f98),
            text_on_dark: hex(0xf0efec),
            text_on_light: hex(0x111111),
            accent: hex(0xf0efec),
            used: hex(0x6e6a62),
            free: hex(0x2f2e2b),
            folder_tint: 0.25,
            categories: [
                hex(0xcb445a),
                hex(0xba8904),
                hex(0x8544af),
                hex(0x618bf9),
                hex(0x04a89d),
                hex(0x237701),
                hex(0x7d7366),
                hex(0x8a8a95),
                hex(0x4d4b46),
            ],
        }
    }

    pub fn category(&self, c: Category) -> Color32 {
        self.categories[c as usize]
    }

    /// Dark or light text, whichever reads better on a fill.
    pub fn text_on(&self, fill: Color32) -> Color32 {
        let lum = 0.2126 * fill.r() as f32 + 0.7152 * fill.g() as f32 + 0.0722 * fill.b() as f32;
        if lum > 150.0 {
            self.text_on_light
        } else {
            self.text_on_dark
        }
    }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}
