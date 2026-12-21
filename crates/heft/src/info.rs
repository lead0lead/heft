//! The panel beside the map: what's under the crosshair, its numbers, and
//! what can be done with it.

use eframe::egui::{self, Color32, CornerRadius, RichText, Sense, vec2};
use heft_geom::{Category, Map};
use heft_scan::Kind;

use crate::app::format_bytes;
use crate::picker::{Place, State};
use crate::style::bold;
use crate::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    OpenWith,
    ShowInFolder,
    Terminal,
    CopyPath,
    Rescan,
    MoveToTrash,
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Open => "Open",
            Action::OpenWith => "Open with…",
            Action::ShowInFolder => "Show in folder",
            Action::Terminal => "Terminal here",
            Action::CopyPath => "Copy path",
            Action::Rescan => "Rescan",
            Action::MoveToTrash => "Move to Trash",
        }
    }

    /// What a place in the disk picker offers.
    pub const FOR_PLACE: [Action; 4] = [
        Action::Open,
        Action::ShowInFolder,
        Action::Terminal,
        Action::CopyPath,
    ];

    /// What makes sense for an entry: "Open with" only for files, rescanning
    /// only folders (and not in a saved scan), and the trash for anything
    /// but the root.
    pub fn for_entry(kind: Kind, root: bool, saved: bool) -> Vec<Action> {
        let mut actions = vec![Action::Open];
        if kind != Kind::Dir {
            actions.push(Action::OpenWith);
        }
        actions.extend([Action::ShowInFolder, Action::Terminal, Action::CopyPath]);
        if kind == Kind::Dir && !saved {
            actions.push(Action::Rescan);
        }
        if !root {
            actions.push(Action::MoveToTrash);
        }
        actions
    }
}

pub struct Item<'a> {
    pub map: &'a Map,
    pub node: usize,
    /// What to call it: the place's name for the root.
    pub name: &'a str,
    /// What the root is called ("Home"), for "40% of Home".
    pub root_name: &'a str,
    pub path: &'a str,
    /// A picture of it, for files that have one.
    pub preview: Option<&'a egui::TextureHandle>,
    /// Something in its folder changed on disk since the scan.
    pub changed: bool,
    /// From a scan saved by heft-scan, which can't be rescanned here.
    pub saved: bool,
}

/// Draws the panel; returns the action clicked, if any.
pub fn panel(ui: &mut egui::Ui, item: &Item, theme: &Theme) -> Option<Action> {
    let map = item.map;
    let e = &map.entries[item.node];
    let mut clicked = None;
    ui.spacing_mut().item_spacing.y = 4.0;
    if let Some(texture) = item.preview {
        ui.add(
            egui::Image::new(texture)
                .max_size(vec2(ui.available_width(), 200.0))
                .corner_radius(6),
        );
        ui.add_space(6.0);
    }
    ui.add(egui::Label::new(RichText::new(item.name).font(bold(14.0)).color(theme.text)).wrap());

    if e.kind != Kind::Dir {
        let (category, _) = map.dominant(item.node);
        ui.horizontal(|ui| {
            dot(ui, theme.category(category));
            ui.label(category.label());
        });
    }
    let mut size = format_bytes(e.size);
    if let Some(p) = map.parent(item.node) {
        let parent = &map.entries[p];
        if parent.size > 0 {
            let parent_name = if p == 0 {
                item.root_name
            } else {
                parent.name.as_str()
            };
            size += &format!(
                " · {} of {parent_name}",
                percent(e.size as f64 / parent.size as f64)
            );
        }
    }
    ui.label(size);
    if e.kind == Kind::Dir {
        ui.label(format!("{} files", group_digits(e.files)));
        if e.unreadable {
            ui.label(RichText::new("Some contents couldn't be read").color(theme.text_muted));
        }
        if e.mount_point {
            ui.label(RichText::new("Another drive, not scanned here").color(theme.text_muted));
        }
        breakdown(ui, map, item.node, theme);
    } else {
        ui.label(format!("Modified {}", format_date(e.mtime)));
    }
    if item.changed {
        // Quiet on purpose: the map stays as scanned until asked, so it
        // never shifts by itself.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Changed since the scan").color(theme.text_muted));
            if ui.link(RichText::new("Rescan").color(theme.text)).clicked() {
                clicked = Some(Action::Rescan);
            }
        });
    }

    ui.add_space(8.0);
    ui.add(egui::Label::new(RichText::new(item.path).monospace().color(theme.text_muted)).wrap());
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for action in Action::for_entry(e.kind, item.node == 0, item.saved) {
            if ui.button(action.label()).clicked() {
                clicked = Some(action);
            }
        }
    });
    clicked
}

/// The panel while the disk picker is open: the place under the pointer or
/// in the middle, or the whole computer when neither.
pub fn place_panel(
    ui: &mut egui::Ui,
    places: &[Place],
    place: Option<usize>,
    theme: &Theme,
) -> Option<Action> {
    ui.spacing_mut().item_spacing.y = 4.0;
    let title = |ui: &mut egui::Ui, text: &str| {
        ui.add(egui::Label::new(RichText::new(text).font(bold(14.0)).color(theme.text)).wrap());
    };
    let Some(i) = place else {
        title(ui, "This computer");
        let (count, total, used) = places
            .iter()
            .filter_map(|p| p.space)
            .fold((0, 0, 0), |(n, t, u), (total, used)| {
                (n + 1, t + total, u + used)
            });
        let disks = if count == 1 {
            "1 disk".to_owned()
        } else {
            format!("{count} disks")
        };
        ui.label(format!(
            "{disks} · {} of {} used",
            format_bytes(used),
            format_bytes(total)
        ));
        return None;
    };
    let p = &places[i];
    title(ui, &p.name);
    match p.space {
        Some((total, used)) => {
            ui.label(format!(
                "{} of {} used",
                format_bytes(used),
                format_bytes(total)
            ));
            ui.label(format!("{} free", format_bytes(total.saturating_sub(used))));
        }
        None => {
            if let Some(used) = p.used() {
                ui.label(format_bytes(used));
            }
        }
    }
    let note = match (&p.state, &p.map) {
        (State::Scanning, _) => Some("Scanning…".to_owned()),
        (State::Failed(e), _) => Some(e.clone()),
        (State::Idle, None) => Some("Open it to see what's on it.".to_owned()),
        (State::Idle, Some(_)) => None,
    };
    if let Some(note) = note {
        ui.add(egui::Label::new(RichText::new(note).color(theme.text_muted)).wrap());
    }
    if let Some(map) = &p.map {
        breakdown(ui, map, 0, theme);
    }
    ui.add_space(8.0);
    ui.add(
        egui::Label::new(
            RichText::new(p.path.display().to_string())
                .monospace()
                .color(theme.text_muted),
        )
        .wrap(),
    );
    ui.add_space(10.0);
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for action in Action::FOR_PLACE {
            if ui.button(action.label()).clicked() {
                clicked = Some(action);
            }
        }
    });
    clicked
}

fn breakdown(ui: &mut egui::Ui, map: &Map, node: usize, theme: &Theme) {
    let b = map.breakdown(node);
    let total = b.total();
    if total == 0 {
        return;
    }
    ui.add_space(8.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(5), theme.rim);
    let mut x = rect.min.x;
    for c in Category::ALL {
        let w = rect.width() * b.get(c) as f32 / total as f32;
        if w > 0.0 {
            painter.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, rect.min.y), vec2(w, rect.height())),
                0,
                theme.category(c),
            );
            x += w;
        }
    }
    // Round the bar's ends over the segments.
    painter.rect_stroke(
        rect,
        CornerRadius::same(5),
        egui::Stroke::new(2.0, theme.background),
        egui::StrokeKind::Outside,
    );
    ui.add_space(6.0);
    // One row per category: dot and name on the left, size and share in
    // fixed columns on the right, so nothing is cut off.
    for c in Category::ALL {
        let bytes = b.get(c);
        if (bytes as f64) / (total as f64) < 0.001 {
            continue;
        }
        ui.horizontal(|ui| {
            dot(ui, theme.category(c));
            ui.label(c.label());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_sized(
                    vec2(34.0, 16.0),
                    egui::Label::new(
                        RichText::new(format!(
                            "{}%",
                            (100.0 * bytes as f64 / total as f64).round()
                        ))
                        .color(theme.text_muted),
                    ),
                );
                ui.label(RichText::new(format_bytes(bytes)).font(bold(13.0)));
            });
        });
    }
}

fn dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(2), color);
}

pub fn percent(share: f64) -> String {
    let p = share * 100.0;
    if p < 1.0 {
        format!("{p:.2}%")
    } else if p < 10.0 {
        format!("{p:.1}%")
    } else {
        format!("{p:.0}%")
    }
}

pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "4 Apr 2021" for a Unix time in seconds (UTC; a day either way doesn't matter here).
pub fn format_date(seconds: i64) -> String {
    // Howard Hinnant's civil_from_days.
    let z = seconds.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{day} {} {year}", MONTHS[(month - 1) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates_and_numbers() {
        assert_eq!(format_date(0), "1 Jan 1970");
        assert_eq!(format_date(1_796_083_200), "1 Dec 2026");
        assert_eq!(format_date(951_782_400), "29 Feb 2000");
        assert_eq!(group_digits(1_384_912), "1,384,912");
        assert_eq!(group_digits(999), "999");
        assert_eq!(percent(0.4), "40%");
        assert_eq!(percent(0.0123), "1.2%");
    }
}
