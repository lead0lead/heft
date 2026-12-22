//! Colors: every color heft draws comes from one of these named slots. The
//! file-type colors were chosen by search, not by eye: six hues held
//! within 10° of their anchors (video crimson, images gold, audio violet,
//! documents blue, archives teal, apps green), with lightness varied, so
//! that every pair stays apart for protanopes and deuteranopes (OKLab
//! ΔE ≥ 9.9 in both modes) and for everyone else (≥ 18.7). Any two can sit
//! side by side on the map, so all pairs count. Caches, trash and other are
//! quiet grays on purpose.
//!
//! A theme.toml in heft's config folder replaces them: the slots by name,
//! file types under [categories], and optionally a base16 scheme to start
//! from. Anything left out keeps heft's own light or dark value.

use std::path::{Path, PathBuf};

use eframe::egui::Color32;
use heft_geom::Category;
use heft_geom::label::wants_dark_text;

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// A font family for fontconfig, or the desktop's own font.
    pub font: Option<String>,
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
            dark: false,
            font: None,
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
            dark: true,
            font: None,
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
        let rgb = |c: Color32| [c.r(), c.g(), c.b()];
        if wants_dark_text(rgb(fill), rgb(self.text_on_light), rgb(self.text_on_dark)) {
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

/// Where heft looks for a theme: $XDG_CONFIG_HOME/heft/theme.toml.
pub fn config_file() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|h| h.join(".config")))?;
    Some(config.join("heft/theme.toml"))
}

/// The files a theme.toml reads: itself and the base16 scheme it names,
/// if any, so both can be watched for changes.
pub fn sources(path: &Path) -> Vec<PathBuf> {
    let mut files = vec![path.to_owned()];
    if let Ok(table) = std::fs::read_to_string(path)
        .unwrap_or_default()
        .parse::<toml::Table>()
        && let Some(base16) = table.get("base16").and_then(|v| v.as_str())
    {
        files.push(expand_home(base16, path));
    }
    files
}

/// Reads a theme file. Problems come back as one line each, for a toast.
pub fn load(path: &Path) -> Result<Theme, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let table: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| e.message().to_owned())?;
    let base16 = match table.get("base16") {
        Some(v) => {
            let file = expand_home(v.as_str().ok_or("base16 should be a path in quotes")?, path);
            let text =
                std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            Some(from_base16(&text).map_err(|e| format!("{}: {e}", file.display()))?)
        }
        None => None,
    };
    let dark = match table.get("dark") {
        Some(v) => v.as_bool().ok_or("dark should be true or false")?,
        None => base16.as_ref().is_some_and(|t| t.dark),
    };
    let mut theme = base16.unwrap_or_else(|| if dark { Theme::dark() } else { Theme::light() });
    theme.dark = dark;
    for (key, value) in &table {
        match key.as_str() {
            "name" | "dark" | "base16" => {}
            "font" => {
                let font = value.as_str().ok_or("font should be a name in quotes")?;
                theme.font = font_family(font);
            }
            "folder_tint" => {
                let tint = value.as_float().or(value.as_integer().map(|i| i as f64));
                theme.folder_tint =
                    tint.filter(|t| (0.0..=1.0).contains(t))
                        .ok_or("folder_tint should be between 0 and 1")? as f32;
            }
            "categories" => {
                let table = value.as_table().ok_or("categories should be a table")?;
                for (key, value) in table {
                    let c = Category::ALL
                        .into_iter()
                        .find(|c| c.key() == key)
                        .ok_or_else(|| format!("no file type called {key}"))?;
                    theme.categories[c as usize] = color(key, value)?;
                }
            }
            _ => {
                *theme
                    .slot(key)
                    .ok_or_else(|| format!("no color called {key}"))? = color(key, value)?
            }
        }
    }
    Ok(theme)
}

impl Theme {
    fn slot(&mut self, key: &str) -> Option<&mut Color32> {
        Some(match key {
            "background" => &mut self.background,
            "disk" => &mut self.disk,
            "rim" => &mut self.rim,
            "gap" => &mut self.gap,
            "root" => &mut self.root,
            "text" => &mut self.text,
            "text_muted" => &mut self.text_muted,
            "text_on_dark" => &mut self.text_on_dark,
            "text_on_light" => &mut self.text_on_light,
            "accent" => &mut self.accent,
            "used" => &mut self.used,
            "free" => &mut self.free,
            _ => return None,
        })
    }
}

fn color(key: &str, value: &toml::Value) -> Result<Color32, String> {
    value
        .as_str()
        .and_then(parse_hex)
        .ok_or_else(|| format!("{key} should be a color like \"#1d1d24\""))
}

/// "#rrggbb", with or without the #.
fn parse_hex(text: &str) -> Option<Color32> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(hex)
}

/// The first family of a CSS-style list ("Inter, sans-serif"); the
/// generic families mean the desktop's own font.
fn font_family(list: &str) -> Option<String> {
    let first = list.split(',').next()?.trim().trim_matches(['"', '\'']);
    let generic = ["", "system-ui", "sans-serif", "ui-sans-serif"];
    (!generic.contains(&first)).then(|| first.to_owned())
}

/// A path from a theme file: "~/" is the home folder, and a relative path
/// is taken from the theme file's folder.
fn expand_home(text: &str, theme_file: &Path) -> PathBuf {
    match text.strip_prefix("~/") {
        Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
        None => theme_file.parent().unwrap_or(Path::new("/")).join(text),
    }
}

/// A theme from a base16 (or base24) scheme, in its YAML or JSON form,
/// mapped onto the slots.
pub fn from_base16(text: &str) -> Result<Theme, String> {
    let mut base = [None; 16];
    let mut rest = text;
    while let Some(k) = rest.find("base0") {
        rest = &rest[k + 5..];
        let Some(slot) = rest.chars().next().and_then(|c| c.to_digit(16)) else {
            continue;
        };
        // Past the key's closing quote and the colon, to the value.
        let value = rest[1..].trim_start_matches(['"', '\'', ':', ' ', '\t', '#']);
        if let Some(c) = value.get(..6).and_then(parse_hex) {
            base[slot as usize].get_or_insert(c);
        }
    }
    let missing: Vec<String> = [0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15]
        .into_iter()
        .filter(|&i| base[i].is_none())
        .map(|i| format!("base0{i:X}"))
        .collect();
    if !missing.is_empty() {
        return Err(format!("missing {}", missing.join(", ")));
    }
    let b = |i: usize| base[i].unwrap();
    let dark = luminance(b(0)) < 0.4;
    Ok(Theme {
        dark,
        font: None,
        background: b(1),
        disk: b(0),
        rim: b(2),
        gap: b(0),
        // Between the disk and the rim, so the root stands apart from the
        // disk in every scheme. base01 often does, but in some (Catppuccin)
        // it's darker than base00, and the root would read as a hole.
        root: mix(b(0), b(2), 0.6),
        text: b(5),
        text_muted: b(4),
        text_on_dark: if dark { b(5) } else { b(0) },
        text_on_light: if dark { b(0) } else { b(5) },
        accent: b(5),
        used: b(3),
        free: b(2),
        folder_tint: 0.25,
        categories: [
            b(8),
            b(0xA),
            b(0xE),
            b(0xD),
            b(0xC),
            b(0xB),
            b(0xF),
            b(3),
            b(4),
        ],
    })
}

/// Relative luminance, 0 to 1.
fn luminance(c: Color32) -> f32 {
    let ch = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("heft-theme-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_a_full_theme_and_keeps_the_rest() {
        let dir = temp_dir("export");
        let file = write(
            &dir,
            "theme.toml",
            "name = \"mine\"\ndark = true\nbackground = \"#000000\"\nfont = \"system-ui, sans-serif\"\nfolder_tint = 0.5\n\n[categories]\nvideo = \"#ff0000\"\n",
        );
        let theme = load(&file).unwrap();
        assert!(theme.dark);
        assert_eq!(theme.background, Color32::BLACK);
        assert_eq!(
            theme.categories[Category::Video as usize],
            Color32::from_rgb(255, 0, 0)
        );
        assert_eq!(theme.disk, Theme::dark().disk);
        assert_eq!(theme.font, None);
        assert_eq!(theme.folder_tint, 0.5);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn says_what_is_wrong() {
        let dir = temp_dir("wrong");
        let check = |text: &str, wanted: &str| {
            let error = load(&write(&dir, "theme.toml", text)).unwrap_err();
            assert!(error.contains(wanted), "{error}");
        };
        check("bakground = \"#000000\"", "no color called bakground");
        check("text = \"black\"", "text should be a color");
        check(
            "[categories]\nmovies = \"#000000\"",
            "no file type called movies",
        );
        check("folder_tint = 3", "between 0 and 1");
        check("text = ", "");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn starts_from_a_base16_scheme() {
        let dir = temp_dir("base16");
        let scheme: String = (0..16)
            .map(|i| {
                format!(
                    "base0{i:X}: \"{:02x}{:02x}{:02x}\"\n",
                    i * 16,
                    i * 16,
                    i * 16
                )
            })
            .collect();
        write(&dir, "scheme.yaml", &format!("scheme: \"Grays\"\n{scheme}"));
        let file = write(
            &dir,
            "theme.toml",
            "base16 = \"scheme.yaml\"\naccent = \"#ff0000\"\n",
        );
        let theme = load(&file).unwrap();
        assert!(theme.dark);
        assert_eq!(theme.disk, Color32::from_rgb(0, 0, 0));
        assert_eq!(theme.text, Color32::from_rgb(0x50, 0x50, 0x50));
        assert_eq!(theme.accent, Color32::from_rgb(255, 0, 0));
        assert_eq!(sources(&file), [file.clone(), dir.join("scheme.yaml")]);
        let json = r##"{"base00": "#ffffff", "base01": "#eeeeee"}"##;
        assert!(from_base16(json).unwrap_err().contains("missing base02"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
