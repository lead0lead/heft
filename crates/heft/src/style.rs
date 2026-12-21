//! egui's look, made from heft's themes: the system's own fonts, and
//! widgets, popups and panels in the theme's colors, so the frame around the
//! map matches the prototype rather than egui's defaults.

use std::process::Command;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, Style, TextStyle, vec2,
};

use crate::theme::Theme;

/// The family for bold text. egui's "strong" only changes color, so a bold
/// face is loaded as its own family.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Loads the desktop's sans, bold and monospace fonts (as fontconfig
/// resolves them; the sans and bold can be a family the theme names),
/// keeping egui's own fonts behind them for missing glyphs.
pub fn load_fonts(ctx: &egui::Context, family: Option<&str>) {
    let sans = family.unwrap_or("sans-serif").to_owned();
    let mut fonts = FontDefinitions::default();
    let fallback_sans = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let fallback_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    // fontconfig answers one pattern per call; asked all at once, the
    // three calls take about as long as one.
    let [sans_font, bold_font, mono_font] = std::thread::scope(|s| {
        [sans.clone(), format!("{sans}:bold"), "monospace".to_owned()]
            .map(|pattern| s.spawn(move || system_font(&pattern)))
            .map(|t| t.join().unwrap())
    });
    let mut family = |name: &str, font: Option<Vec<u8>>, fallback: &[String]| -> Vec<String> {
        let mut list = Vec::new();
        if let Some(bytes) = font {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            list.push(name.to_owned());
        }
        list.extend(fallback.iter().cloned());
        list
    };
    let sans = family("system-sans", sans_font, &fallback_sans);
    let bold = family("system-bold", bold_font, &fallback_sans);
    let mono = family("system-mono", mono_font, &fallback_mono);
    fonts.families.insert(FontFamily::Proportional, sans);
    fonts.families.insert(FontFamily::Name("bold".into()), bold);
    fonts.families.insert(FontFamily::Monospace, mono);
    ctx.set_fonts(fonts);
}

fn system_font(pattern: &str) -> Option<Vec<u8>> {
    let output = Command::new("fc-match")
        .args(["-f", "%{file}", pattern])
        .output()
        .ok()?;
    let path = String::from_utf8(output.stdout).ok()?;
    // egui reads TrueType and OpenType files, not collections.
    if path.ends_with(".ttc") {
        return None;
    }
    std::fs::read(path.trim()).ok()
}

/// egui's style in a theme's colors.
pub fn style(theme: &Theme) -> Style {
    let mut style = Style {
        text_styles: [
            (
                TextStyle::Heading,
                FontId::new(15.0, FontFamily::Name("bold".into())),
            ),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(13.0)),
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Monospace, FontId::monospace(11.0)),
        ]
        .into(),
        ..Style::default()
    };
    style.spacing.item_spacing = vec2(6.0, 4.0);
    style.spacing.button_padding = vec2(9.0, 4.0);
    style.spacing.menu_margin = Margin::same(4);

    let v = &mut style.visuals;
    *v = if theme.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.override_text_color = Some(theme.text);
    v.weak_text_color = Some(theme.text_muted);
    v.hyperlink_color = theme.text;
    v.panel_fill = theme.background;
    v.window_fill = theme.disk;
    v.window_stroke = Stroke::new(1.0, theme.rim);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(46),
    };
    v.popup_shadow = v.window_shadow;
    v.extreme_bg_color = theme.disk;
    v.faint_bg_color = theme.disk;
    v.selection.bg_fill = theme.rim;
    v.selection.stroke = Stroke::new(1.0, theme.accent);

    let radius = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, theme.rim);
    w.noninteractive.fg_stroke = Stroke::new(1.0, theme.text);
    w.noninteractive.corner_radius = radius;
    // Buttons: outlined on the disk color, as in the prototype; the outline
    // darkens on hover.
    w.inactive.weak_bg_fill = theme.disk;
    w.inactive.bg_fill = theme.disk;
    w.inactive.bg_stroke = Stroke::new(1.0, theme.rim);
    w.inactive.fg_stroke = Stroke::new(1.0, theme.text);
    w.inactive.corner_radius = radius;
    w.hovered.weak_bg_fill = theme.disk;
    w.hovered.bg_fill = theme.disk;
    w.hovered.bg_stroke = Stroke::new(1.0, theme.text_muted);
    w.hovered.fg_stroke = Stroke::new(1.0, theme.text);
    w.hovered.corner_radius = radius;
    w.hovered.expansion = 0.0;
    w.active.weak_bg_fill = theme.rim;
    w.active.bg_fill = theme.rim;
    w.active.bg_stroke = Stroke::new(1.0, theme.text);
    w.active.fg_stroke = Stroke::new(1.0, theme.text);
    w.active.corner_radius = radius;
    w.active.expansion = 0.0;
    w.open = w.active;
    style
}
