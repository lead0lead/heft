//! The window: the map in the middle, the path along the top. Scanning
//! happens on another thread; until it's done the root disc says so.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Vec2, pos2, vec2};
use heft_geom::hyper::{Disk, distance, follow, project, towards, unproject};
use heft_geom::{Map, ORIGIN, Polar, Settings};

use crate::gpu::{self, MapGpu, Outline};
use crate::scene::{self, Screen};
use crate::theme::Theme;

/// Glide timing: a base, plus this much per hyperbolic unit travelled, up to a cap.
const GLIDE_BASE: f64 = 0.28;
const GLIDE_PER_UNIT: f64 = 0.09;
const GLIDE_MAX: f64 = 0.9;
/// How much of a throw's speed is left after each 1/60 s.
const FRICTION: f64 = 0.93;
/// Pinching steps one level once this much zoom (as a log) has added up.
const PINCH_STEP: f32 = 0.18;

struct Glide {
    from: Polar,
    /// Where the target appeared, seen from `from`.
    to: Disk,
    start: f64,
    duration: f64,
}

pub struct App {
    gpu: Option<MapGpu>,
    scanning: Option<Receiver<Result<Map, String>>>,
    started: Instant,
    failed: Option<String>,
    map: Option<Map>,
    place: String,
    camera: Polar,
    /// The cell under the crosshair.
    current: usize,
    hovered: Option<usize>,
    history: Vec<usize>,
    glide: Option<Glide>,
    /// Disk units per second the content keeps moving after a throw.
    fling: Option<Disk>,
    drag_last: Option<Disk>,
    pinch: f32,
    last_step: f64,
    frame_ms: f32,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, root: PathBuf, place: String) -> App {
        let gpu = cc.wgpu_render_state.as_ref().map(MapGpu::new);
        let (send, receive) = channel();
        let ctx = cc.egui_ctx.clone();
        std::thread::spawn(move || {
            let result = heft_scan::scan(&root, heft_scan::Options::default())
                .map(|tree| Map::from_scan(tree, Settings::default()))
                .map_err(|e| format!("{}: {e}", root.display()));
            let _ = send.send(result);
            ctx.request_repaint();
        });
        App {
            gpu,
            scanning: Some(receive),
            started: Instant::now(),
            failed: None,
            map: None,
            place,
            camera: ORIGIN,
            current: 0,
            hovered: None,
            history: Vec::new(),
            glide: None,
            fling: None,
            drag_last: None,
            pinch: 0.0,
            last_step: 0.0,
            frame_ms: 0.0,
        }
    }

    /// Moves the camera, without letting it drift off past the outermost cells.
    fn set_camera(&mut self, c: Polar) {
        let Some(map) = &self.map else { return };
        let under = map.locate(c);
        let limit = map.entries[under].r1 + 1.0;
        self.camera = if c.rho > limit {
            Polar {
                rho: limit,
                theta: c.theta,
            }
        } else {
            c
        };
        self.current = under;
    }

    fn glide_to(&mut self, target: Polar, now: f64) {
        self.fling = None;
        let units = distance(self.camera, target);
        self.glide = Some(Glide {
            from: self.camera,
            to: project(target, self.camera),
            start: now,
            duration: (GLIDE_BASE + GLIDE_PER_UNIT * units).min(GLIDE_MAX),
        });
    }

    fn go_to(&mut self, node: usize, now: f64) {
        let Some(map) = &self.map else { return };
        let target = map.anchor(node);
        if node != self.current {
            self.history.push(self.current);
        }
        self.glide_to(target, now);
    }

    fn name_of(&self, node: usize) -> String {
        match &self.map {
            Some(_) if node == 0 => self.place.clone(),
            Some(map) => map.entries[node].name.clone(),
            None => String::new(),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if let Some(receiver) = &self.scanning {
            match receiver.try_recv() {
                Ok(Ok(map)) => {
                    self.map = Some(map);
                    self.scanning = None;
                    self.set_camera(ORIGIN);
                }
                Ok(Err(e)) => {
                    self.failed = Some(e);
                    self.scanning = None;
                }
                Err(_) => {}
            }
        }

        let dark = ui.ctx().system_theme() == Some(egui::Theme::Dark);
        let theme = if dark { Theme::dark() } else { Theme::light() };
        ui.ctx().set_visuals(if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });

        egui::Panel::top("path")
            .frame(
                egui::Frame::NONE
                    .fill(theme.background)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| self.path_bar(ui, &theme));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme.background))
            .show(ui, |ui| self.map_view(ui, frame, &theme));
    }
}

impl App {
    fn path_bar(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let now = ui.input(|i| i.time);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let Some(map) = &self.map else {
                ui.label(egui::RichText::new(&self.place).strong());
                return;
            };
            let path = map.path(self.current);
            let mut target = None;
            for (k, &node) in path.iter().enumerate() {
                if k > 0 {
                    ui.label(egui::RichText::new("/").color(theme.text_muted));
                }
                let name = if node == 0 {
                    self.place.clone()
                } else {
                    map.entries[node].name.clone()
                };
                let text = egui::RichText::new(name).color(theme.text);
                let text = if k == 0 { text.strong() } else { text };
                if node == self.current {
                    ui.label(text);
                } else if ui.link(text).clicked() {
                    target = Some(node);
                }
            }
            ui.label(
                egui::RichText::new(format_bytes(map.entries[self.current].size))
                    .color(theme.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{:.1} ms", self.frame_ms))
                        .small()
                        .color(theme.text_muted),
                );
            });
            if let Some(node) = target {
                self.go_to(node, now);
            }
        });
    }

    fn map_view(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame, theme: &Theme) {
        let rect = ui.max_rect();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point();
        let center = rect.center();
        let radius = (rect.width().min(rect.height()) / 2.0 - 16.0).max(10.0);
        // Input works in egui points, drawing in physical pixels.
        let points = Screen {
            cx: center.x,
            cy: center.y,
            r: radius,
        };
        let pixels = Screen {
            cx: (center.x - rect.min.x) * ppp,
            cy: (center.y - rect.min.y) * ppp,
            r: radius * ppp,
        };

        if self.map.is_none() {
            self.waiting(ui, points, theme);
            return;
        }

        let (now, dt) = ui.input(|i| (i.time, (i.stable_dt as f64).min(0.05)));
        self.handle_input(ui, &response, points, now);

        if let Some(g) = &self.glide {
            let t = ((now - g.start) / g.duration).min(1.0);
            let (from, to) = (g.from, g.to);
            if t >= 1.0 {
                self.glide = None;
            }
            self.set_camera(unproject(towards(to, ease_in_out(t)), from));
        }
        if let Some(v) = self.fling {
            let c = unproject(Disk::new(-v.x * dt, -v.y * dt), self.camera);
            self.set_camera(c);
            let keep = FRICTION.powf(dt * 60.0);
            let v = v.scale(keep);
            self.fling = (v.norm() > 0.02).then_some(v);
        }
        if self.glide.is_some() || self.fling.is_some() {
            ui.ctx().request_repaint();
        }

        let started = Instant::now();
        let map = self.map.as_ref().unwrap();
        let (cells, labels) = scene::visible(map, self.camera, pixels, theme, theme.root);
        let find = |node: usize| cells.iter().find(|c| c.node == node);
        let mut outlines = Vec::new();
        if let Some(cell) = find(self.current) {
            outlines.push(Outline {
                cell,
                width: 1.5,
                color: theme.text_muted,
            });
        }
        let busy = self.glide.is_some() || self.fling.is_some() || self.drag_last.is_some();
        if let Some(cell) = self.hovered.filter(|_| !busy).and_then(find) {
            outlines.push(Outline {
                cell,
                width: 2.0,
                color: theme.text,
            });
        }
        let size = [
            (rect.width() * ppp).round() as u32,
            (rect.height() * ppp).round() as u32,
        ];
        if let (Some(gpu), Some(rs)) = (&mut self.gpu, frame.wgpu_render_state()) {
            let id = gpu.render(
                rs,
                &gpu::Frame {
                    size,
                    screen: pixels,
                    background: theme.background,
                    disk: theme.disk,
                    rim: theme.rim,
                    gap: theme.gap,
                    cells: &cells,
                    outlines: &outlines,
                    pixels_per_point: ppp,
                },
            );
            ui.painter().image(
                id,
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        let painter = ui.painter();
        for label in &labels {
            let pos = rect.min + vec2(label.pos[0], label.pos[1]) / ppp;
            let size = label.size;
            let room = label.room / ppp;
            let name = fit(ui, &self.name_of(label.node), size, room);
            if name.chars().count() < 3 && name != self.name_of(label.node) {
                continue;
            }
            let font = FontId::proportional(size);
            if label.two_lines {
                painter.text(
                    pos - vec2(0.0, size * 0.55),
                    Align2::CENTER_CENTER,
                    name,
                    font,
                    label.color,
                );
                let bytes = format_bytes(map.entries[label.node].size);
                painter.text(
                    pos + vec2(0.0, size * 0.65),
                    Align2::CENTER_CENTER,
                    bytes,
                    FontId::proportional(size - 1.0),
                    label.color.gamma_multiply(0.8),
                );
            } else {
                painter.text(pos, Align2::CENTER_CENTER, name, font, label.color);
            }
        }
        // The crosshair marks the point the path describes.
        let stroke = egui::Stroke::new(1.0, theme.accent);
        painter.line_segment([center - vec2(6.0, 0.0), center + vec2(6.0, 0.0)], stroke);
        painter.line_segment([center - vec2(0.0, 6.0), center + vec2(0.0, 6.0)], stroke);
        self.frame_ms = 0.9 * self.frame_ms + 0.1 * started.elapsed().as_secs_f32() * 1000.0;
    }

    /// The cell drawn at a screen point, if any (past the outermost cells there's none).
    fn hit(&self, screen: Screen, p: Pos2) -> Option<usize> {
        let map = self.map.as_ref()?;
        let z = screen.disk(p.x, p.y);
        if z.norm2() >= 1.0 {
            return None;
        }
        let at = unproject(z, self.camera);
        let node = map.locate(at);
        (at.rho <= map.entries[node].r1).then_some(node)
    }

    fn handle_input(&mut self, ui: &egui::Ui, response: &egui::Response, screen: Screen, now: f64) {
        let inside = |z: Disk| z.norm2() < 0.97 * 0.97;
        let pointer = response.interact_pointer_pos().or(response.hover_pos());

        if response.drag_started() {
            self.glide = None;
            self.fling = None;
            self.drag_last = pointer.map(|p| screen.disk(p.x, p.y));
        }
        if response.dragged()
            && let (Some(p), Some(last)) = (pointer, self.drag_last)
        {
            let z = screen.disk(p.x, p.y);
            if inside(z) && inside(last) {
                let c = follow(unproject(last, self.camera), last, z, self.camera);
                self.set_camera(c);
            }
            self.drag_last = Some(z);
        }
        if response.drag_stopped() {
            self.drag_last = None;
            // egui's pointer velocity is in points per second; a pause
            // before letting go brings it to nearly zero, which means
            // "put it here", not "throw it".
            let v = ui.input(|i| i.pointer.velocity());
            let disk_v = Disk::new((v.x / screen.r) as f64, (v.y / screen.r) as f64);
            if disk_v.norm() > 0.25 {
                self.fling = Some(disk_v);
            }
        }
        if response.clicked()
            && let Some(node) = pointer.and_then(|p| self.hit(screen, p))
        {
            self.go_to(node, now);
        }

        self.hovered = response.hover_pos().and_then(|p| self.hit(screen, p));

        if response.hovered() {
            // Two-finger scrolling pans, measured from the center so the
            // speed doesn't depend on where the pointer is.
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            if scroll != Vec2::ZERO {
                let to = Disk::new((scroll.x / screen.r) as f64, (scroll.y / screen.r) as f64);
                if inside(to) {
                    self.glide = None;
                    self.fling = None;
                    let c = follow(self.camera, Disk::ZERO, to, self.camera);
                    self.set_camera(c);
                }
            }
            // Pinching (or Ctrl+wheel) steps one level in or out.
            if zoom != 1.0 {
                self.pinch += zoom.ln();
                if self.pinch.abs() > PINCH_STEP && now - self.last_step > 0.28 {
                    let into = self.pinch > 0.0;
                    self.pinch = 0.0;
                    self.last_step = now;
                    let map = self.map.as_ref().unwrap();
                    let target = if into {
                        self.hovered
                            .filter(|&h| h != self.current)
                            .or_else(|| map.children(self.current).next())
                    } else {
                        map.parent(self.current)
                    };
                    if let Some(t) = target {
                        self.go_to(t, now);
                    }
                }
            }
        }

        let (up, home, back) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Backspace) || i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::Home),
                i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft),
            )
        });
        if up && let Some(p) = self.map.as_ref().unwrap().parent(self.current) {
            self.go_to(p, now);
        }
        if home {
            self.go_to(0, now);
        }
        if back && let Some(previous) = self.history.pop() {
            let target = self.map.as_ref().unwrap().anchor(previous);
            self.glide_to(target, now);
        }
    }

    /// Before there's a map: the disk and its root disc, saying what's happening.
    fn waiting(&self, ui: &mut egui::Ui, screen: Screen, theme: &Theme) {
        let painter = ui.painter();
        let center = pos2(screen.cx, screen.cy);
        painter.circle(
            center,
            screen.r,
            theme.disk,
            egui::Stroke::new(1.0, theme.rim),
        );
        let r = (Settings::default().root_radius / 2.0).tanh() as f32 * screen.r;
        painter.circle_filled(center, r, theme.root);
        let (title, detail) = match &self.failed {
            Some(e) => (format!("Couldn't scan {}", self.place), e.clone()),
            None => (
                self.place.clone(),
                format!("Scanning… {} s", self.started.elapsed().as_secs()),
            ),
        };
        painter.text(
            center - vec2(0.0, 10.0),
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(16.0),
            theme.text,
        );
        painter.text(
            center + vec2(0.0, 12.0),
            Align2::CENTER_CENTER,
            detail,
            FontId::proportional(12.0),
            theme.text_muted,
        );
        if self.failed.is_none() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

fn ease_in_out(t: f64) -> f64 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Shortens text with an ellipsis to fit a width (egui points).
fn fit(ui: &egui::Ui, text: &str, size: f32, width: f32) -> String {
    let measure = |s: &str| {
        ui.ctx().fonts_mut(|f| {
            f.layout_no_wrap(s.to_owned(), FontId::proportional(size), Color32::WHITE)
                .size()
                .x
        })
    };
    if measure(text) <= width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        if measure(&candidate) <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "…"
}

pub fn format_bytes(n: u64) -> String {
    let units = ["B", "kB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1000.0 && i < units.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if v < 10.0 && i > 0 {
        format!("{v:.1} {}", units[i])
    } else {
        format!("{} {}", v.round(), units[i])
    }
}
