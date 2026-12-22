//! The window: the map (or the disk picker) in the middle, the path along
//! the top, the panel on the right. Scanning and every change to a map
//! (rescan, trash, undo) happen on other threads; maps are shared so the
//! window keeps drawing them meanwhile.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Vec2, pos2, vec2};
use heft_geom::hyper::{Disk, distance, follow, project, towards, unproject};
use heft_geom::{Edit, Map, ORIGIN, Polar, Settings};
use heft_scan::{Kind, Node};

use notify::Watcher;

use crate::desktop;
use crate::goto;
use crate::gpu::{self, Layer, MapGpu, Outline};
use crate::info::{self, Action};
use crate::picker::{self, Place, State};
use crate::preview;
use crate::scene::{self, Screen};
use crate::style;
use crate::theme::{self, Theme};

/// Glide timing: a base, plus this much per hyperbolic unit travelled, up to a cap.
const GLIDE_BASE: f64 = 0.28;
const GLIDE_PER_UNIT: f64 = 0.09;
const GLIDE_MAX: f64 = 0.9;
/// How much of a throw's speed is left after each 1/60 s.
const FRICTION: f64 = 0.93;
/// Pinching steps one level once this much zoom (as a log) has added up.
const PINCH_STEP: f32 = 0.18;
/// Seconds the map takes to fade in over the picker, or out of it.
const FADE: f64 = 0.26;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Map,
    Picker,
}

/// What to do when a glide arrives.
enum Then {
    Enter(usize),
    Picker,
}

struct Glide {
    from: Polar,
    /// Where the target appeared, seen from `from`.
    to: Disk,
    start: f64,
    duration: f64,
    then: Option<Then>,
    /// The folder it heads for, by name, so it can carry on when a scan
    /// redraws the map underneath it.
    aim: Option<Vec<String>>,
}

/// The map's opacity going from one value to the other.
struct Fade {
    start: f64,
    from: f32,
    to: f32,
}

/// A finished background change to a place's map.
enum Edited {
    /// A fresh map, the names of the folder to look at in it, a message, and maybe an undo.
    Done {
        map: Box<Map>,
        keep: Vec<String>,
        message: String,
        undo: Option<Undo>,
    },
    Failed(String),
}

/// What it takes to undo a move to the trash.
struct Undo {
    /// The place it was in.
    place: usize,
    /// The entry gio gave it in the trash.
    entry: String,
    /// Names of the folder it was in, and the item itself as it was.
    parent: Vec<String>,
    kept: Node,
    name: String,
}

struct Toast {
    text: String,
    until: f64,
    undo: Option<Undo>,
}

/// A place's map, and whether the scan is done or this is a snapshot of it.
type Scanned = (usize, Result<Map, String>, bool);
type Loaded = (PathBuf, Option<egui::ColorImage>);
type Finished = (usize, Edited);

pub struct App {
    gpu: Option<MapGpu>,
    /// Whether vello has drawn once yet (see `MapGpu::warm_up`).
    warmed_up: bool,
    started: Instant,
    /// Home and the disks; each keeps its map once scanned.
    places: Vec<Place>,
    /// The place whose map is shown, or was before the picker opened.
    here: usize,
    view: View,
    camera: Polar,
    /// The cell under the crosshair.
    current: usize,
    hovered: Option<usize>,
    history: Vec<usize>,
    picker_camera: Polar,
    picker_hovered: Option<usize>,
    glide: Option<Glide>,
    fade: Option<Fade>,
    /// Disk units per second the content keeps moving after a throw.
    fling: Option<Disk>,
    drag_last: Option<Disk>,
    pinch: f32,
    last_step: f64,
    /// The cell (or place, in the picker) a right-click menu was opened for.
    menu_node: Option<usize>,
    toast: Option<Toast>,
    /// Finished scans of places.
    scans: (Sender<Scanned>, Receiver<Scanned>),
    /// Failures from desktop actions running in the background.
    notices: (Sender<String>, Receiver<String>),
    /// Finished background edits, with the place they were made in.
    edits: (Sender<Finished>, Receiver<Finished>),
    /// What a background edit is doing, while it runs.
    busy: Option<String>,
    /// The item waiting for a yes to the trash.
    confirm_trash: Option<usize>,
    /// The desktop's light or dark preference as last read (0 unknown, 1 dark, 2 light).
    scheme: Arc<AtomicU8>,
    applied_scheme: u8,
    /// Showing a scan saved by heft-scan rather than this machine.
    saved: bool,
    /// The desktop's accent color as 0x1rrggbb, or 0 for none.
    accent: Arc<AtomicU32>,
    /// The desktop asks for less motion: glides and fades become cuts, and
    /// a throw stops where it's let go.
    reduced_motion: Arc<AtomicBool>,
    /// The panel's content height last frame, to center it vertically.
    panel_height: f32,
    /// The path bar's text while it's being edited.
    typing: Option<String>,
    /// A typed path waiting for its place to be on screen: the place and the names in it.
    pending: Option<(usize, Vec<String>)>,
    /// The first-run hint, until someone has tried two ways of moving or dismissed it.
    hint: bool,
    tried: HashSet<&'static str>,
    /// The list of gestures and keys behind "?".
    help: bool,
    /// Preview images by file, and None for files that have none.
    previews: HashMap<PathBuf, Option<egui::TextureHandle>>,
    /// The file the panel shows and since when, so panning past files
    /// doesn't load a preview for each one.
    preview_wanted: Option<(PathBuf, f64)>,
    loading: HashSet<PathBuf>,
    loads: (Sender<Loaded>, Receiver<Loaded>),
    /// The theme from theme.toml, which replaces following the desktop.
    custom: Option<Theme>,
    /// What egui was last set up with: the theme file's theme (or none),
    /// and the font family.
    applied: Option<(Option<Theme>, Option<String>, u32)>,
    /// A problem reading theme.toml, waiting to be shown.
    theme_problem: Option<String>,
    themes: (Sender<ThemeFile>, Receiver<ThemeFile>),
    /// Watches the folder on screen and its subfolders for changes made
    /// outside heft (see `watch`).
    watcher: Option<notify::RecommendedWatcher>,
    watched: Vec<PathBuf>,
    watched_for: Option<PathBuf>,
    disk_changes: Receiver<PathBuf>,
    /// Folders where something changed since the scan.
    changed: HashSet<PathBuf>,
    /// heft's own trash, undo and rescans also change the disk; changes
    /// reported until then are taken to be those.
    quiet_until: f64,
}

/// What's in theme.toml now: a theme, no file, or a problem with it.
type ThemeFile = Result<Option<Theme>, String>;

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        root: PathBuf,
        name: String,
        saved: Option<heft_scan::Saved>,
    ) -> App {
        let gpu = cc.wgpu_render_state.as_ref().map(MapGpu::new);
        let custom = theme::config_file()
            .filter(|f| f.exists())
            .map(|f| theme::load(&f));
        let (custom, theme_problem) = match custom {
            Some(Ok(t)) => (Some(t), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, None),
        };
        style::load_fonts(
            &cc.egui_ctx,
            custom.as_ref().and_then(|t| t.font.as_deref()),
        );
        let themes = channel();
        let (send_change, disk_changes) = channel();
        let ctx = cc.egui_ctx.clone();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else { return };
            // Reading a file, or touching its times, doesn't change its size.
            if matches!(
                event.kind,
                notify::EventKind::Access(_)
                    | notify::EventKind::Modify(notify::event::ModifyKind::Metadata(_))
            ) {
                return;
            }
            for path in event.paths {
                if let Some(folder) = path.parent() {
                    let _ = send_change.send(folder.to_owned());
                }
            }
            ctx.request_repaint();
        })
        .ok();
        watch_theme(themes.0.clone(), cc.egui_ctx.clone());
        let scheme = Arc::new(AtomicU8::new(scheme_code(desktop::prefers_dark())));
        let accent = Arc::new(AtomicU32::new(accent_code(desktop::accent_color())));
        let reduced_motion = Arc::new(AtomicBool::new(desktop::reduced_motion()));
        watch_desktop(
            Arc::clone(&scheme),
            Arc::clone(&accent),
            Arc::clone(&reduced_motion),
            cc.egui_ctx.clone(),
        );
        let drives = match &saved {
            Some(saved) => saved.disks.clone(),
            None => heft_scan::list_disks(),
        };
        let (places, here) = picker::places(&root, &name, drives);
        let mut app = App {
            gpu,
            warmed_up: false,
            started: Instant::now(),
            places,
            here,
            view: View::Map,
            camera: ORIGIN,
            current: 0,
            hovered: None,
            history: Vec::new(),
            picker_camera: ORIGIN,
            picker_hovered: None,
            glide: None,
            fade: None,
            fling: None,
            drag_last: None,
            pinch: 0.0,
            last_step: 0.0,
            menu_node: None,
            toast: None,
            scans: channel(),
            notices: channel(),
            edits: channel(),
            busy: None,
            confirm_trash: None,
            scheme,
            applied_scheme: u8::MAX,
            saved: false,
            accent,
            reduced_motion: Arc::clone(&reduced_motion),
            panel_height: 0.0,
            typing: None,
            pending: None,
            hint: hint_marker().is_some_and(|m| !m.exists()),
            tried: HashSet::new(),
            help: false,
            previews: HashMap::new(),
            preview_wanted: None,
            loading: HashSet::new(),
            loads: channel(),
            custom,
            applied: None,
            theme_problem,
            themes,
            watcher,
            watched: Vec::new(),
            watched_for: None,
            disk_changes,
            changed: HashSet::new(),
            quiet_until: 0.0,
        };
        match saved {
            Some(saved) => app.show_saved(saved.tree, &cc.egui_ctx),
            None => app.scan(here, &cc.egui_ctx),
        }
        app
    }

    fn map(&self) -> Option<&Arc<Map>> {
        self.places[self.here].map.as_ref()
    }

    /// Where an entry is on disk: the place's folder plus the names below it.
    fn full_path(&self, node: usize) -> PathBuf {
        let map = self.map().unwrap();
        let mut path = self.places[self.here].path.clone();
        for &n in &map.path(node)[1..] {
            path.push(&map.entries[n].name);
        }
        path
    }

    fn name_of(&self, node: usize) -> String {
        match self.map() {
            Some(_) if node == 0 => self.places[self.here].name.clone(),
            Some(map) => map.entries[node].name.clone(),
            None => String::new(),
        }
    }

    fn toast(&mut self, text: impl Into<String>, now: f64) {
        self.toast = Some(Toast {
            text: text.into(),
            until: now + 4.0,
            undo: None,
        });
    }

    /// Scans a place in the background; `scans` gets the map.
    /// A scan saved by heft-scan, laid out off the UI thread like a fresh
    /// one. Its other places weren't scanned with it, and scanning them
    /// here would show this machine instead, so they can't be opened (see
    /// `arrived`).
    fn show_saved(&mut self, tree: Node, ctx: &egui::Context) {
        self.saved = true;
        self.places[self.here].state = State::Scanning;
        let (i, send, ctx) = (self.here, self.scans.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = send.send((i, Ok(Map::from_scan(tree, Settings::default())), true));
            ctx.request_repaint();
        });
    }

    fn scan(&mut self, i: usize, ctx: &egui::Context) {
        let place = &mut self.places[i];
        if self.saved || matches!(place.state, State::Scanning) {
            return;
        }
        place.state = State::Scanning;
        let path = place.path.clone();
        let send = self.scans.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // The map grows while the scan runs: each snapshot is laid out
            // here, off the UI thread, and the scan waits for none of it.
            let progress = |tree| {
                let _ = send.send((i, Ok(Map::from_scan(tree, Settings::default())), false));
                ctx.request_repaint();
            };
            let result = heft_scan::scan_live(&path, heft_scan::Options::default(), progress)
                .map(|tree| Map::from_scan(tree, Settings::default()))
                .map_err(|e| format!("Couldn't be scanned: {e}"));
            let _ = send.send((i, result, true));
            ctx.request_repaint();
        });
    }

    fn scanned(&mut self, i: usize, result: Result<Map, String>, last: bool, now: f64) {
        match result {
            Ok(map) => {
                let map = Arc::new(map);
                let before = self.places[i].map.replace(Arc::clone(&map));
                if last {
                    self.places[i].state = State::Idle;
                }
                if i == self.here && self.view == View::Map {
                    match &before {
                        Some(before) => self.carry(before, &map, now),
                        None => {
                            self.set_camera(ORIGIN);
                            self.settle(now);
                        }
                    }
                } else if self.view == View::Picker
                    && self.fade.is_none()
                    && self.glide.is_none()
                    && distance(self.picker_camera, self.places[i].at) < 0.05
                {
                    // Only opened if nobody has moved away meanwhile.
                    self.show(i, now);
                }
                drop_later(before);
            }
            Err(e) => self.places[i].state = State::Failed(e),
        }
    }

    /// Keeps the view steady when a newer map of the same place replaces
    /// the one on screen: the camera stays at the same spot in the same
    /// folder (as a share of its depth and angle), and a glide heads on
    /// for the folder it was going to.
    fn carry(&mut self, before: &Map, after: &Map, now: f64) {
        let names = before.names(self.current);
        let node = after.find(&names);
        let camera = if after.names(node).len() < names.len() {
            after.anchor(node)
        } else if node == 0 {
            self.camera
        } else {
            let (old, new) = (&before.entries[self.current], &after.entries[node]);
            let depth = ((self.camera.rho - old.r0) / (old.r1 - old.r0)).clamp(0.0, 1.0);
            let angle = ((self.camera.theta - old.t0).rem_euclid(std::f64::consts::TAU)
                / (old.t1 - old.t0))
                .clamp(0.0, 1.0);
            Polar {
                rho: new.r0 + depth * (new.r1 - new.r0),
                theta: new.t0 + angle * (new.t1 - new.t0),
            }
        };
        // Node numbers belong to one map.
        self.hovered = None;
        self.menu_node = None;
        self.history.clear();
        self.set_camera(camera);
        match self.glide.take() {
            Some(Glide {
                then: Some(then), ..
            }) => self.glide_to(ORIGIN, now, Some(then)),
            Some(Glide { aim: Some(aim), .. }) => {
                let target = after.find(&aim);
                self.glide_to(after.anchor(target), now, None);
                if let Some(g) = &mut self.glide {
                    g.aim = Some(aim);
                }
            }
            _ => {}
        }
    }

    /// Whether the place on screen is still being scanned, so its map is a
    /// snapshot that changes under any edit.
    fn still_scanning(&mut self, now: f64) -> bool {
        let scanning = matches!(self.places[self.here].state, State::Scanning);
        if scanning {
            self.toast("That can wait until the scan is done", now);
        }
        scanning
    }

    /// Puts a place's map on screen, centered on its root, fading in over the picker.
    fn show(&mut self, i: usize, now: f64) {
        self.here = i;
        self.changed.clear();
        self.glide = None;
        self.fling = None;
        self.hovered = None;
        self.picker_hovered = None;
        self.menu_node = None;
        self.history.clear();
        self.set_camera(ORIGIN);
        self.fade = Some(Fade {
            start: now,
            from: 0.0,
            to: 1.0,
        });
    }

    /// Back out of the map to the picker: to the root first, then the map
    /// fades and the view pulls back to the middle. From the root, the
    /// place's disc looks just like the map's root disc.
    fn open_picker(&mut self, now: f64) {
        if self.view != View::Map || self.map().is_none() || self.fade.is_some() {
            return;
        }
        if distance(self.camera, ORIGIN) > 0.02 {
            self.glide_to(ORIGIN, now, Some(Then::Picker));
            return;
        }
        self.view = View::Picker;
        self.picker_camera = self.places[self.here].at;
        self.picker_hovered = None;
        self.hovered = None;
        self.menu_node = None;
        self.fling = None;
        self.fade = Some(Fade {
            start: now,
            from: 1.0,
            to: 0.0,
        });
    }

    fn enter(&mut self, i: usize, now: f64) {
        let at = self.places[i].at;
        self.glide_to(at, now, Some(Then::Enter(i)));
    }

    fn arrived(&mut self, then: Then, now: f64, ctx: &egui::Context) {
        match then {
            Then::Picker => self.open_picker(now),
            Then::Enter(i) if self.places[i].map.is_some() => self.show(i, now),
            Then::Enter(i) if self.saved => {
                self.places[i].state = State::Failed("Not in this saved scan".to_owned());
            }
            Then::Enter(i) => self.scan(i, ctx),
        }
    }

    /// Starts a desktop call off the UI thread (D-Bus or starting a program
    /// can take a moment); it reports back only if it fails.
    fn launch(
        &self,
        call: fn(&std::path::Path) -> Result<(), String>,
        path: PathBuf,
        ctx: &egui::Context,
    ) {
        let notices = self.notices.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if let Err(e) = call(&path) {
                let _ = notices.send(format!("Couldn't do that: {e}"));
                ctx.request_repaint();
            }
        });
    }

    fn run(&mut self, action: Action, node: usize, ctx: &egui::Context, now: f64) {
        let path = self.full_path(node);
        let call = match action {
            Action::CopyPath => {
                ctx.copy_text(path.display().to_string());
                return self.toast("Path copied", now);
            }
            Action::Rescan | Action::MoveToTrash if self.still_scanning(now) => return,
            Action::Rescan => return self.rescan(self.folder_of(node), ctx),
            Action::MoveToTrash => {
                self.confirm_trash = Some(node);
                return;
            }
            Action::Open => desktop::open,
            Action::OpenWith => desktop::open_with,
            Action::ShowInFolder => desktop::show_in_folder,
            Action::Terminal => desktop::terminal,
        };
        self.launch(call, path, ctx);
    }

    fn run_place(&mut self, action: Action, i: usize, ctx: &egui::Context, now: f64) {
        let path = self.places[i].path.clone();
        match action {
            Action::Open => self.enter(i, now),
            Action::CopyPath => {
                ctx.copy_text(path.display().to_string());
                self.toast("Path copied", now);
            }
            // A place is a folder of its own: its contents are what to show.
            Action::ShowInFolder => self.launch(desktop::open, path, ctx),
            Action::Terminal => self.launch(desktop::terminal, path, ctx),
            Action::OpenWith | Action::Rescan | Action::MoveToTrash => {}
        }
    }

    /// Runs a change to a place's map in the background; the result comes
    /// back through `edits` as a fresh map. One at a time.
    fn edit(
        &mut self,
        place: usize,
        busy: String,
        ctx: &egui::Context,
        work: impl FnOnce(Arc<Map>) -> Result<Edited, String> + Send + 'static,
    ) {
        let Some(map) = self.places[place].map.clone() else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(busy);
        let send = self.edits.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send((place, work(map).unwrap_or_else(Edited::Failed)));
            ctx.request_repaint();
        });
    }

    /// Scans a folder again (the root: the whole place) and swaps in what's there now.
    fn rescan(&mut self, node: usize, ctx: &egui::Context) {
        if self.saved {
            let now = ctx.input(|i| i.time);
            return self.toast("This is a saved scan; it can't be rescanned here", now);
        }
        let Some(map) = self.map() else { return };
        let path = self.full_path(node);
        let name = self.name_of(node);
        let keep = map.names(self.current);
        let before = map.entries[node].size;
        self.edit(self.here, format!("Rescanning {name}…"), ctx, move |map| {
            let tree = heft_scan::scan(&path, heft_scan::Options::default())
                .map_err(|e| format!("Couldn't rescan {name}: {e}"))?;
            let change = tree.disk as i64 - before as i64;
            let tree = if node == 0 {
                tree
            } else {
                map.edited(Edit::Replace(node, tree))
            };
            let note = if change.unsigned_abs() < 1_000_000 {
                "no real change".to_owned()
            } else {
                let sign = if change > 0 { "+" } else { "−" };
                format!("{sign}{}", format_bytes(change.unsigned_abs()))
            };
            Ok(Edited::Done {
                map: Box::new(Map::from_scan(tree, Settings::default())),
                keep,
                message: format!("Rescanned {name}: {note}"),
                undo: None,
            })
        });
    }

    fn trash(&mut self, node: usize, ctx: &egui::Context) {
        let Some(map) = self.map() else { return };
        let path = self.full_path(node);
        let name = self.name_of(node);
        let parent = map.names(map.parent(node).unwrap_or(0));
        let place = self.here;
        self.edit(
            place,
            format!("Moving “{name}” to the trash…"),
            ctx,
            move |map| {
                let entry = desktop::trash(&path)
                    .map_err(|e| format!("Couldn't move it to the trash: {e}"))?;
                let kept = map.subtree(node);
                let tree = map.edited(Edit::Remove(node));
                Ok(Edited::Done {
                    map: Box::new(Map::from_scan(tree, Settings::default())),
                    keep: parent.clone(),
                    message: format!("Moved “{name}” to the trash"),
                    undo: entry.map(|entry| Undo {
                        place,
                        entry,
                        parent,
                        kept,
                        name: name.clone(),
                    }),
                })
            },
        );
    }

    fn undo(&mut self, undo: Undo, ctx: &egui::Context) {
        let name = undo.name.clone();
        self.edit(
            undo.place,
            format!("Putting “{name}” back…"),
            ctx,
            move |map| {
                desktop::restore(&undo.entry).map_err(|e| format!("Couldn't put it back: {e}"))?;
                let parent = map.find(&undo.parent);
                let mut keep = map.names(parent);
                keep.push(undo.kept.name.to_string_lossy().into_owned());
                let tree = map.edited(Edit::Insert(parent, undo.kept));
                Ok(Edited::Done {
                    map: Box::new(Map::from_scan(tree, Settings::default())),
                    keep,
                    message: format!("Put “{name}” back"),
                    undo: None,
                })
            },
        );
    }

    /// Takes a fresh map from an edit; if it's the place on screen, looks
    /// at the same folder in it, or as near as still exists.
    fn finished(&mut self, place: usize, edited: Edited, now: f64) {
        self.busy = None;
        self.changed.clear();
        self.quiet_until = now + 2.0;
        match edited {
            Edited::Done {
                map,
                keep,
                message,
                undo,
            } => {
                let target = map.find(&keep);
                let camera = if target == 0 {
                    ORIGIN
                } else {
                    map.anchor(target)
                };
                drop_later(self.places[place].map.replace(Arc::from(map)));
                if place == self.here {
                    self.glide = None;
                    self.fling = None;
                    self.hovered = None;
                    self.menu_node = None;
                    self.history.clear();
                    self.set_camera(camera);
                }
                let until = now + if undo.is_some() { 10.0 } else { 4.0 };
                self.toast = Some(Toast {
                    text: message,
                    until,
                    undo,
                });
            }
            Edited::Failed(e) => self.toast(e, now),
        }
    }

    fn camera_now(&self) -> Polar {
        match self.view {
            View::Map => self.camera,
            View::Picker => self.picker_camera,
        }
    }

    fn move_camera(&mut self, c: Polar) {
        match self.view {
            View::Map => self.set_camera(c),
            View::Picker => {
                let limit = picker::limit(&self.places);
                self.picker_camera = if c.rho > limit {
                    Polar {
                        rho: limit,
                        theta: c.theta,
                    }
                } else {
                    c
                };
            }
        }
    }

    /// Moves the map's camera, without letting it drift off past the outermost cells.
    fn set_camera(&mut self, c: Polar) {
        let Some(map) = self.map() else { return };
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

    fn glide_to(&mut self, target: Polar, now: f64, then: Option<Then>) {
        self.fling = None;
        let from = self.camera_now();
        let units = distance(from, target);
        self.glide = Some(Glide {
            from,
            to: project(target, from),
            start: now,
            duration: if self.still() {
                0.0
            } else {
                (GLIDE_BASE + GLIDE_PER_UNIT * units).min(GLIDE_MAX)
            },
            then,
            aim: None,
        });
    }

    fn go_to(&mut self, node: usize, now: f64) {
        let Some(map) = self.map() else { return };
        let target = map.anchor(node);
        let aim = map.names(node);
        if node != self.current {
            self.history.push(self.current);
        }
        self.glide_to(target, now, None);
        if let Some(g) = &mut self.glide {
            g.aim = Some(aim);
        }
    }

    /// Whether to keep the view still: the desktop asked for less motion.
    fn still(&self) -> bool {
        self.reduced_motion.load(Ordering::Relaxed)
    }

    /// The place the picker's panel describes: under the pointer, or in the middle.
    fn picker_focus(&self) -> Option<usize> {
        self.picker_hovered
            .or_else(|| picker::centered(&self.places, self.picker_camera))
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let now = ui.input(|i| i.time);
        while let Ok((i, result, last)) = self.scans.1.try_recv() {
            self.scanned(i, result, last, now);
        }
        while let Ok((place, edited)) = self.edits.1.try_recv() {
            self.finished(place, edited, now);
        }
        while let Ok((path, image)) = self.loads.1.try_recv() {
            // A small cache: enough to look back and forth between a few files.
            if self.previews.len() > 48 {
                self.previews.clear();
            }
            let texture = image.map(|image| {
                ui.ctx().load_texture(
                    path.display().to_string(),
                    image,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.loading.remove(&path);
            self.previews.insert(path, texture);
        }

        let theme = self.apply_theme(ui.ctx(), now);
        while let Ok(folder) = self.disk_changes.try_recv() {
            if now > self.quiet_until {
                self.changed.insert(folder);
            }
        }
        let settled = self.glide.is_none()
            && self.fling.is_none()
            && self.drag_last.is_none()
            && self.fade.is_none();
        if self.view == View::Map && self.map().is_some() && settled {
            self.watch();
        }

        egui::Panel::top("path")
            .frame(
                egui::Frame::NONE
                    .fill(theme.background)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| self.path_bar(ui, &theme));
        // The panel is there from the start, so the disk doesn't move over
        // when the first scan finishes.
        egui::Panel::right("info")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(300.0)
            .frame(egui::Frame::NONE.fill(theme.background))
            .show(ui, |ui| {
                // Centered vertically beside the disk, using the height the
                // content had last frame; in a window too short for it, it
                // scrolls instead of running off the bottom.
                let free = ui.available_height() - self.panel_height;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space((free / 2.0).max(16.0));
                        let inner = egui::Frame::NONE
                            .inner_margin(egui::Margin {
                                left: 12,
                                right: 24,
                                top: 0,
                                bottom: 12,
                            })
                            .show(ui, |ui| self.info_panel(ui, &theme));
                        self.panel_height = inner.response.rect.height();
                    });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme.background))
            .show(ui, |ui| self.map_view(ui, frame, &theme));
        self.show_toast(ui, &theme);
        self.show_help(ui, &theme);
        self.confirm(ui.ctx(), &theme);
    }
}

impl App {
    fn info_panel(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let now = ui.input(|i| i.time);
        if self.view == View::Picker {
            let focus = self.picker_focus();
            if let Some(action) = info::place_panel(ui, &self.places, focus, theme)
                && let Some(i) = focus
            {
                self.run_place(action, i, ui.ctx(), now);
            }
            return;
        }
        if self.map().is_none() {
            let place = &self.places[self.here];
            ui.label(
                egui::RichText::new(&place.name)
                    .font(style::bold(14.0))
                    .color(theme.text),
            );
            let status = match &place.state {
                State::Failed(e) => e.clone(),
                _ => "Scanning…".to_owned(),
            };
            ui.label(egui::RichText::new(status).color(theme.text_muted));
            return;
        }
        let node = self.current;
        let name = self.name_of(node);
        let full = self.full_path(node);
        let map = Arc::clone(self.map().unwrap());
        let preview = if map.entries[node].kind == Kind::Dir {
            None
        } else {
            self.preview(full.clone(), ui.ctx(), now)
        };
        let path = full.display().to_string();
        let item = info::Item {
            map: &map,
            node,
            name: &name,
            root_name: &self.places[self.here].name,
            path: &path,
            preview: preview.as_ref(),
            changed: self.changed_here(),
            saved: self.saved,
        };
        if let Some(action) = info::panel(ui, &item, theme) {
            self.run(action, node, ui.ctx(), now);
        }
    }

    /// Sets egui up for the theme in use: theme.toml's when there is one
    /// (kept as it was while the file has a problem), else heft's own light
    /// or dark, following the desktop. Returns the theme to draw with.
    fn apply_theme(&mut self, ctx: &egui::Context, now: f64) -> Theme {
        while let Ok(file) = self.themes.1.try_recv() {
            match file {
                Ok(theme) => self.custom = theme,
                Err(e) => self.theme_problem = Some(e),
            }
        }
        if let Some(e) = self.theme_problem.take() {
            self.toast = Some(Toast {
                text: format!("theme.toml: {e}"),
                until: now + 8.0,
                undo: None,
            });
        }
        let font = self.custom.as_ref().and_then(|t| t.font.clone());
        let accent = self.accent.load(Ordering::Relaxed);
        let wanted = (self.custom.clone(), font.clone(), accent);
        if self.applied.as_ref() != Some(&wanted) {
            if self.applied.as_ref().is_some_and(|(_, f, _)| *f != font) {
                style::load_fonts(ctx, font.as_deref());
            }
            match &self.custom {
                Some(t) => {
                    let mode = if t.dark {
                        egui::Theme::Dark
                    } else {
                        egui::Theme::Light
                    };
                    ctx.set_style_of(mode, style::style(t));
                    ctx.set_theme(mode);
                }
                None => {
                    ctx.set_style_of(egui::Theme::Light, style::style(&self.built_in(false)));
                    ctx.set_style_of(egui::Theme::Dark, style::style(&self.built_in(true)));
                    // Picked up again from the desktop just below.
                    self.applied_scheme = u8::MAX;
                }
            }
            self.applied = Some(wanted);
        }
        if let Some(t) = &self.custom {
            return t.clone();
        }
        let scheme = self.scheme.load(Ordering::Relaxed);
        if scheme != self.applied_scheme {
            self.applied_scheme = scheme;
            ctx.set_theme(match scheme {
                1 => egui::ThemePreference::Dark,
                2 => egui::ThemePreference::Light,
                _ => egui::ThemePreference::System,
            });
        }
        self.built_in(ctx.theme() == egui::Theme::Dark)
    }

    /// heft's own light or dark theme, with the desktop's accent when it has
    /// one. A theme.toml sets its own accent, so this is only for these.
    fn built_in(&self, dark: bool) -> Theme {
        let mut theme = if dark { Theme::dark() } else { Theme::light() };
        let accent = self.accent.load(Ordering::Relaxed);
        if accent != 0 {
            theme.accent =
                Color32::from_rgb((accent >> 16) as u8, (accent >> 8) as u8, accent as u8);
        }
        theme
    }

    /// The preview for a file, once loaded; asked for only after the panel
    /// has shown that file for a moment.
    fn preview(
        &mut self,
        path: PathBuf,
        ctx: &egui::Context,
        now: f64,
    ) -> Option<egui::TextureHandle> {
        const DELAY: f64 = 0.15;
        if let Some(texture) = self.previews.get(&path) {
            return texture.clone();
        }
        let since = match &self.preview_wanted {
            Some((wanted, since)) if *wanted == path => *since,
            _ => {
                self.preview_wanted = Some((path, now));
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(DELAY));
                return None;
            }
        };
        if now - since < DELAY {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(DELAY - (now - since)));
        } else if self.loading.insert(path.clone()) {
            // As wide as the panel, in physical pixels.
            let max = (264.0 * ctx.pixels_per_point()) as u32;
            let send = self.loads.0.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let image = preview::load(&path, max);
                let _ = send.send((path, image));
                ctx.request_repaint();
            });
        }
        None
    }

    fn show_toast(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let now = ui.input(|i| i.time);
        while let Ok(text) = self.notices.1.try_recv() {
            self.toast(text, now);
        }
        if self.toast.as_ref().is_some_and(|t| now > t.until) {
            self.toast = None;
        }
        // While an edit runs, its progress takes the toast's place.
        let text = match (&self.busy, &self.toast) {
            (Some(busy), _) => busy.clone(),
            (None, Some(t)) => t.text.clone(),
            (None, None) => return,
        };
        let offers_undo =
            self.busy.is_none() && self.toast.as_ref().is_some_and(|t| t.undo.is_some());
        let mut undo_clicked = false;
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -18.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(theme.text)
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(text).color(theme.disk));
                            if offers_undo {
                                let label = egui::RichText::new("Undo")
                                    .font(style::bold(13.0))
                                    .color(theme.disk)
                                    .underline();
                                undo_clicked =
                                    ui.add(egui::Button::new(label).frame(false)).clicked();
                            }
                        });
                    });
            });
        if undo_clicked && let Some(undo) = self.toast.take().and_then(|t| t.undo) {
            self.undo(undo, ui.ctx());
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(200));
    }

    /// Asks before moving anything to the trash. Cancel has the focus, so
    /// Enter on reflex doesn't confirm.
    fn confirm(&mut self, ctx: &egui::Context, theme: &Theme) {
        let Some(node) = self.confirm_trash else {
            return;
        };
        let Some(map) = self.map() else { return };
        let e = &map.entries[node];
        let what = if e.kind == Kind::Dir {
            format!(
                "{}, {} files",
                format_bytes(e.size),
                info::group_digits(e.files)
            )
        } else {
            format_bytes(e.size)
        };
        let name = self.name_of(node);
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("confirm trash")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            ui.label(
                egui::RichText::new(format!("Move “{name}” to the trash?")).font(style::bold(14.0)),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!(
                    "{what}. You can get it back from the trash until it's emptied."
                ))
                .color(theme.text_muted),
            );
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(egui::RichText::new("Move to Trash").font(style::bold(13.0)))
                    .clicked()
                {
                    answer = Some(true);
                }
                let cancel = ui.button("Cancel");
                if cancel.clicked() {
                    answer = Some(false);
                }
                if !ui.memory(|m| m.focused().is_some()) {
                    cancel.request_focus();
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        if let Some(yes) = answer {
            self.confirm_trash = None;
            if yes {
                self.trash(node, ctx);
            }
        }
    }

    fn path_bar(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let now = ui.input(|i| i.time);
        let ctx = ui.ctx().clone();
        if self.typing.is_none()
            && self.confirm_trash.is_none()
            && ui.input_mut(|i| {
                i.consume_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::L,
                ))
            })
        {
            self.start_typing(&ctx);
        }
        if self.typing.is_some() {
            self.path_field(ui, now);
            return;
        }
        let mut target = None;
        let mut picker = false;
        let mut rescan = false;
        let mut edit = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let map = match (self.view, self.map()) {
                (View::Map, Some(map)) => Some(map),
                (View::Picker, _) => {
                    ui.label(egui::RichText::new("This computer").font(style::bold(13.0)));
                    None
                }
                (View::Map, None) => {
                    ui.label(
                        egui::RichText::new(&self.places[self.here].name).font(style::bold(13.0)),
                    );
                    None
                }
            };
            if let Some(map) = map {
                for (k, &node) in map.path(self.current).iter().enumerate() {
                    if k == 0 {
                        picker = place_button(ui, &self.places[self.here].name, theme)
                            .on_hover_text("Show all disks")
                            .clicked();
                        continue;
                    }
                    ui.label(egui::RichText::new("/").color(theme.text_muted));
                    let text = egui::RichText::new(&map.entries[node].name).color(theme.text);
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
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let place = &self.places[self.here];
                if self.view == View::Map && place.map.is_some() && !self.saved {
                    let scanning = matches!(place.state, State::Scanning);
                    rescan = ui
                        .add_enabled(
                            self.busy.is_none() && !scanning,
                            egui::Button::new("Rescan"),
                        )
                        .on_hover_text(format!("Rescan {} (F5)", place.name))
                        .clicked();
                }
                if let (State::Scanning, Some(map)) = (&place.state, &place.map) {
                    let files = info::group_digits(map.entries[0].files);
                    ui.label(
                        egui::RichText::new(format!("Scanning… {files} files so far"))
                            .color(theme.text_muted),
                    );
                }
                // The empty rest of the bar turns it into a text field, as in file managers.
                edit = ui
                    .allocate_response(ui.available_size(), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::Text)
                    .on_hover_text("Type a path (Ctrl+L)")
                    .clicked();
            });
        });
        if let Some(node) = target {
            self.go_to(node, now);
        }
        if picker {
            self.open_picker(now);
        }
        if rescan && !self.still_scanning(now) {
            self.rescan(0, &ctx);
        }
        if edit {
            self.start_typing(&ctx);
        }
    }

    /// A folder itself, or the folder holding a file.
    fn folder_of(&self, node: usize) -> usize {
        let map = self.map().unwrap();
        if map.entries[node].kind == Kind::Dir {
            node
        } else {
            map.parent(node).unwrap_or(0)
        }
    }

    /// Watches the folder on screen and its subfolders (each on its own,
    /// not everything below), so a change a level or two down shows in the
    /// panel. Watching the whole place would mean a watch per folder, over
    /// a hundred thousand in a home folder. Big folders get their largest
    /// 256 subfolders watched.
    fn watch(&mut self) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let folder = self.folder_of(self.current);
        let path = self.full_path(folder);
        if self.watched_for.as_ref() == Some(&path) {
            return;
        }
        let mut list = vec![path.clone()];
        list.extend(
            map.children(folder)
                .filter(|&c| map.entries[c].kind == Kind::Dir && !map.entries[c].mount_point)
                .take(256)
                .map(|c| path.join(&map.entries[c].name)),
        );
        let Some(watcher) = &mut self.watcher else {
            return;
        };
        for old in self.watched.drain(..) {
            let _ = watcher.unwatch(&old);
        }
        for new in &list {
            let _ = watcher.watch(new, notify::RecursiveMode::NonRecursive);
        }
        self.watched = list;
        self.watched_for = Some(path);
    }

    /// Whether something changed on disk in the folder on screen since the scan.
    fn changed_here(&self) -> bool {
        let folder = self.full_path(self.folder_of(self.current));
        self.changed.iter().any(|c| c.starts_with(&folder))
    }

    /// The folder typed paths are taken from: the one on screen.
    fn typing_base(&self) -> PathBuf {
        match (self.view, self.map()) {
            (View::Map, Some(_)) => self.full_path(self.folder_of(self.current)),
            _ => self.places[self.picker_focus().unwrap_or(self.here)]
                .path
                .clone(),
        }
    }

    /// Turns the path bar into a text field holding the path on screen, all selected.
    fn start_typing(&mut self, ctx: &egui::Context) {
        let path = match (self.view, self.map()) {
            (View::Map, Some(_)) => self.full_path(self.current),
            _ => self.typing_base(),
        };
        let text = path.display().to_string();
        let id = path_field_id();
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text_selection::CCursorRange::select_all_str(
                &text,
            )));
        state.store(ctx, id);
        ctx.memory_mut(|m| m.request_focus(id));
        self.typing = Some(text);
    }

    /// The path bar as a text field. Enter goes there, Tab finishes a
    /// folder name, and Escape or clicking elsewhere puts the path back.
    fn path_field(&mut self, ui: &mut egui::Ui, now: f64) {
        let id = path_field_id();
        let ctx = ui.ctx().clone();
        let base = self.typing_base();
        let text = self.typing.as_mut().unwrap();
        if ui.memory(|m| m.has_focus(id))
            && ui.input(|i| i.key_pressed(egui::Key::Tab))
            && let Some(done) = goto::complete(text, &base)
        {
            *text = done;
            if let Some(mut state) = egui::TextEdit::load_state(&ctx, id) {
                let end = egui::text::CCursor::end_of_str(text);
                state
                    .cursor
                    .set_char_range(Some(egui::text_selection::CCursorRange::one(end)));
                state.store(&ctx, id);
            }
        }
        let response = egui::TextEdit::singleline(text)
            .id(id)
            .lock_focus(true)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(6, 1))
            .show(ui)
            .response;
        if !response.lost_focus() {
            return;
        }
        // Taken here, so the map doesn't also act on them (Enter opens,
        // Escape leaves the picker).
        let (enter, _) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        if !enter {
            self.typing = None;
            return;
        }
        let typed = text.clone();
        match self.go_to_typed(&typed, now, &ctx) {
            Ok(()) => self.typing = None,
            Err(e) => {
                self.toast(e, now);
                ctx.memory_mut(|m| m.request_focus(id));
            }
        }
    }

    /// Goes to a typed path: a glide within the place on screen, or out
    /// through the picker to the place it's in (scanning that first if
    /// needed). A folder in no place at all becomes a place of its own.
    fn go_to_typed(&mut self, typed: &str, now: f64, ctx: &egui::Context) -> Result<(), String> {
        let path = goto::expand(typed, &self.typing_base());
        if std::fs::symlink_metadata(&path).is_err() {
            return Err(format!("There's nothing at {}", path.display()));
        }
        let (i, names) = match goto::locate(&self.places, &path) {
            Some(found) => found,
            None => (picker::add(&mut self.places, &path), Vec::new()),
        };
        self.pending = Some((i, names));
        match (self.view, self.map()) {
            (View::Map, Some(_)) if i == self.here => self.settle(now),
            (View::Map, Some(_)) => self.open_picker(now),
            (View::Map, None) => {
                self.here = i;
                if self.places[i].map.is_some() {
                    self.set_camera(ORIGIN);
                    self.settle(now);
                } else {
                    self.scan(i, ctx);
                }
            }
            (View::Picker, _) => self.enter(i, now),
        }
        Ok(())
    }

    /// Once the place a typed path is in is on screen, glides to the path,
    /// or as near as the last scan knows.
    fn settle(&mut self, now: f64) {
        let Some((i, names)) = self.pending.take() else {
            return;
        };
        let Some(map) = self.map().filter(|_| i == self.here) else {
            return;
        };
        let node = map.find(&names);
        let missing = (map.path(node).len() - 1 < names.len())
            .then(|| names[map.path(node).len() - 1].clone());
        self.go_to(node, now);
        if let Some(name) = missing {
            self.toast(
                format!("“{name}” isn't in the last scan; rescan to see it"),
                now,
            );
        }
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
            pixels_per_point: 1.0,
        };
        let pixels = Screen {
            cx: (center.x - rect.min.x) * ppp,
            cy: (center.y - rect.min.y) * ppp,
            r: radius * ppp,
            pixels_per_point: ppp,
        };

        if self.view == View::Map && (self.map().is_none() || !self.warmed_up) {
            // The window is up with the waiting disc by the second frame,
            // so vello's slow first draw goes there, not on the map's
            // first frame. (On another thread it races wgpu's surface setup.)
            if ui.ctx().cumulative_frame_nr() > 0 && !self.warmed_up {
                if let (Some(gpu), Some(rs)) = (&mut self.gpu, frame.wgpu_render_state()) {
                    gpu.warm_up(rs);
                }
                self.warmed_up = true;
                ui.ctx().request_repaint();
            }
            self.waiting(ui, points, theme);
            return;
        }

        let (now, dt) = ui.input(|i| (i.time, (i.stable_dt as f64).min(0.05)));
        let mut map_alpha = if self.view == View::Map { 1.0 } else { 0.0 };
        if let Some(f) = &self.fade {
            let t = if self.still() {
                1.0
            } else {
                ((now - f.start) / FADE).min(1.0)
            };
            map_alpha = f.from + (f.to - f.from) * ease_in_out(t) as f32;
            if t >= 1.0 {
                let into_map = f.to > 0.5;
                self.fade = None;
                if into_map {
                    self.view = View::Map;
                    self.settle(now);
                } else if let Some((i, _)) = self.pending {
                    self.enter(i, now);
                } else {
                    self.glide_to(ORIGIN, now, None);
                }
            }
            ui.ctx().request_repaint();
        } else {
            self.handle_input(ui, &response, points, now);
            self.hover_and_menu(&response, points, theme, now);
        }

        if let Some(g) = &self.glide {
            let t = if g.duration > 0.0 {
                ((now - g.start) / g.duration).min(1.0)
            } else {
                1.0
            };
            let c = unproject(towards(g.to, ease_in_out(t)), g.from);
            self.move_camera(c);
            if t >= 1.0
                && let Some(then) = self.glide.take().and_then(|g| g.then)
            {
                self.arrived(then, now, ui.ctx());
            }
        }
        if let Some(v) = self.fling {
            let c = unproject(Disk::new(-v.x * dt, -v.y * dt), self.camera_now());
            self.move_camera(c);
            let v = v.scale(FRICTION.powf(dt * 60.0));
            self.fling = (v.norm() > 0.02).then_some(v);
        }
        let scanning = self
            .places
            .iter()
            .any(|p| matches!(p.state, State::Scanning));
        if self.glide.is_some() || self.fling.is_some() || (scanning && self.view == View::Picker) {
            ui.ctx().request_repaint();
        }

        let moving = self.glide.is_some() || self.fling.is_some() || self.drag_last.is_some();
        let settled = !moving && self.fade.is_none();
        let picture = (self.view == View::Picker || self.fade.is_some()).then(|| {
            let hovered = self.picker_hovered.filter(|_| settled);
            picker::draw(&self.places, self.picker_camera, pixels, theme, hovered)
        });
        let map = self.map().filter(|_| map_alpha > 0.0).cloned();
        let (cells, labels) = match &map {
            Some(map) => scene::visible(map, self.camera, pixels, theme, theme.root),
            None => (Vec::new(), Vec::new()),
        };
        let find = |node: usize| cells.iter().find(|c| c.node == node);
        let mut outlines = Vec::new();
        if self.view == View::Map && self.fade.is_none() {
            if let Some(cell) = find(self.current) {
                outlines.push(Outline {
                    cell,
                    width: 1.5,
                    color: theme.text_muted,
                });
            }
            if let Some(cell) = self.hovered.filter(|_| settled).and_then(find) {
                outlines.push(Outline {
                    cell,
                    width: 2.0,
                    color: theme.text,
                });
            }
        }
        if let Some(cell) = picture.as_ref().and_then(|p| p.edge.as_ref()) {
            outlines.push(Outline {
                cell,
                width: 2.0,
                color: theme.text,
            });
        }
        let mut layers = Vec::new();
        if let Some(p) = &picture {
            layers.push(Layer {
                cells: &p.cells,
                alpha: 1.0,
            });
        }
        layers.push(Layer {
            cells: &cells,
            alpha: map_alpha,
        });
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
                    layers: &layers,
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
        let at = |p: [f32; 2]| rect.min + vec2(p[0], p[1]) / ppp;
        // Text in the middle of the view marks the spot as well as the
        // crosshair does, and is hard to read under it.
        let mut covered = false;
        if let Some(p) = &picture {
            covered |= self.picker_text(ui, p, &at, 1.0 - map_alpha, points.r, center, now, theme);
        }
        if let Some(map) = &map {
            for label in &labels {
                let pos = at(label.pos);
                let size = label.size;
                let full = self.name_of(label.node);
                let name = fit(ui, &full, size, label.room);
                if name.chars().count() < 4 && name != full {
                    continue;
                }
                let color = label.color.gamma_multiply(map_alpha);
                let small = FontId::proportional(size - 1.0);
                let bytes = format_bytes(map.entries[label.node].size);
                let drawn = if label.two_lines && text_width(ui, &bytes, &small) <= label.room {
                    let above = painter.text(
                        pos - vec2(0.0, size * 0.55),
                        Align2::CENTER_CENTER,
                        name,
                        FontId::proportional(size),
                        color,
                    );
                    let below = painter.text(
                        pos + vec2(0.0, size * 0.65),
                        Align2::CENTER_CENTER,
                        bytes,
                        small,
                        color.gamma_multiply(0.88),
                    );
                    above.union(below)
                } else {
                    painter.text(
                        pos,
                        Align2::CENTER_CENTER,
                        name,
                        FontId::proportional(size),
                        color,
                    )
                };
                covered |= covers(drawn, center);
            }
        }
        // The crosshair marks the point the path describes.
        let shown = ui
            .ctx()
            .animate_bool_with_time(egui::Id::unique("crosshair"), !covered, 0.15);
        let stroke = egui::Stroke::new(1.0, theme.accent.gamma_multiply(shown));
        painter.line_segment([center - vec2(6.0, 0.0), center + vec2(6.0, 0.0)], stroke);
        painter.line_segment([center - vec2(0.0, 6.0), center + vec2(0.0, 6.0)], stroke);
    }

    /// The picker's spokes and text, over the rings the GPU drew. Each line
    /// of a place's text has fallbacks, longest first; the first that fits
    /// is used, and text too small to read is left out. Returns whether any
    /// of it is in the middle of the view.
    #[allow(clippy::too_many_arguments)]
    fn picker_text(
        &self,
        ui: &egui::Ui,
        picture: &picker::Picture,
        at: &dyn Fn([f32; 2]) -> Pos2,
        alpha: f32,
        radius: f32,
        center: Pos2,
        now: f64,
        theme: &Theme,
    ) -> bool {
        let mut covered = false;
        let painter = ui.painter();
        let fade = |c: Color32| c.gamma_multiply(alpha);
        for spoke in &picture.spokes {
            let line: Vec<Pos2> = spoke.iter().map(|&p| at(p)).collect();
            painter.add(egui::Shape::line(
                line,
                egui::Stroke::new(1.0, fade(theme.rim)),
            ));
        }
        let (hub, scale) = picture.hub;
        let size = (scale * radius * 0.07).min(13.0);
        if size >= 8.0 {
            let drawn = painter.text(
                at(hub),
                Align2::CENTER_CENTER,
                "This computer",
                FontId::proportional(size),
                fade(theme.text_muted),
            );
            covered |= covers(drawn, center);
        }
        let ppp = ui.ctx().pixels_per_point();
        for caption in &picture.captions {
            let disc = caption.disc / ppp;
            let size = (disc / 4.0).min(16.0);
            if size < 7.0 {
                continue;
            }
            let width = 1.7 * disc;
            let p = &self.places[caption.place];
            let mut lines: Vec<(Vec<String>, FontId, Color32)> =
                vec![(vec![p.name.clone()], style::bold(size), theme.text)];
            if let Some(used) = p.used() {
                lines.push((
                    vec![format_bytes(used)],
                    FontId::proportional(size * 1.3),
                    theme.text,
                ));
            }
            let notes = match (&p.state, p.space) {
                (State::Scanning, _) => {
                    vec![format!(
                        "Scanning{}",
                        ".".repeat(1 + (now / 0.4) as usize % 3)
                    )]
                }
                (State::Failed(e), _) => vec![e.clone(), "Unavailable".to_owned()],
                (State::Idle, Some((total, used))) => {
                    let free = format_bytes(total.saturating_sub(used));
                    vec![
                        format!("of {} · {free} free", format_bytes(total)),
                        format!("{free} free"),
                    ]
                }
                (State::Idle, None) => Vec::new(),
            };
            if !notes.is_empty() && size >= 9.0 {
                lines.push((notes, FontId::proportional(size * 0.8), theme.text_muted));
            }
            let step = size * 1.25;
            let middle = (lines.len() - 1) as f32 / 2.0;
            for (k, (options, font, color)) in lines.into_iter().enumerate() {
                if let Some(text) = options
                    .into_iter()
                    .find(|t| text_width(ui, t, &font) <= width)
                {
                    let pos = at(caption.pos) + vec2(0.0, (k as f32 - middle) * step);
                    let drawn = painter.text(pos, Align2::CENTER_CENTER, text, font, fade(color));
                    covered |= covers(drawn, center);
                }
            }
        }
        covered
    }

    /// The hover details and the right-click menu, for what's under the pointer.
    fn hover_and_menu(
        &mut self,
        response: &egui::Response,
        screen: Screen,
        theme: &Theme,
        now: f64,
    ) {
        if response.secondary_clicked() {
            self.menu_node = response
                .interact_pointer_pos()
                .and_then(|p| self.hit(screen, p));
        }
        let mut chosen = None;
        if let Some(node) = self.menu_node {
            let (title, actions) = match self.view {
                View::Map => {
                    let kind = self.map().unwrap().entries[node].kind;
                    (
                        self.name_of(node),
                        Action::for_entry(kind, node == 0, self.saved),
                    )
                }
                View::Picker => (self.places[node].name.clone(), Action::FOR_PLACE.to_vec()),
            };
            response.context_menu(|ui| {
                ui.label(egui::RichText::new(&title).color(theme.text_muted));
                ui.separator();
                for action in actions {
                    if action == Action::MoveToTrash {
                        ui.separator();
                    }
                    if ui.button(action.label()).clicked() {
                        chosen = Some(action);
                        ui.close();
                    }
                }
            });
        }
        if let (Some(action), Some(node)) = (chosen, self.menu_node) {
            match self.view {
                View::Map => self.run(action, node, &response.ctx, now),
                View::Picker => self.run_place(action, node, &response.ctx, now),
            }
        }

        let moving = self.glide.is_some() || self.fling.is_some() || self.drag_last.is_some();
        if moving || response.context_menu_opened() || self.view == View::Picker {
            return;
        }
        if let Some(node) = self.hovered {
            let map = self.map().unwrap();
            let e = &map.entries[node];
            let name = self.name_of(node);
            let mut lines = vec![format_bytes(e.size)];
            if let Some(p) = map.parent(node)
                && map.entries[p].size > 0
            {
                lines[0] += &format!(
                    " · {} of {}",
                    info::percent(e.size as f64 / map.entries[p].size as f64),
                    self.name_of(p)
                );
            }
            if e.kind == Kind::Dir {
                lines.push(format!("{} files", info::group_digits(e.files)));
                let (category, share) = map.dominant(node);
                if e.size > 0 {
                    let label = category.label().to_lowercase();
                    lines.push(if share > 0.95 {
                        format!("All {label}")
                    } else {
                        format!("Mostly {label} ({})", info::percent(share))
                    });
                }
            }
            response.clone().on_hover_ui_at_pointer(|ui| {
                ui.label(egui::RichText::new(name).font(style::bold(13.0)));
                for line in lines {
                    ui.label(line);
                }
            });
        }
    }

    /// The cell (or in the picker, the place) drawn at a screen point, if any.
    fn hit(&self, screen: Screen, p: Pos2) -> Option<usize> {
        let z = screen.disk(p.x, p.y);
        if self.view == View::Picker {
            return picker::hit(&self.places, self.picker_camera, z);
        }
        let map = self.map()?;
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
            self.tried("drag");
            self.glide = None;
            self.fling = None;
            self.drag_last = pointer.map(|p| screen.disk(p.x, p.y));
        }
        if response.dragged()
            && let (Some(p), Some(last)) = (pointer, self.drag_last)
        {
            let z = screen.disk(p.x, p.y);
            if inside(z) && inside(last) {
                let camera = self.camera_now();
                self.move_camera(follow(unproject(last, camera), last, z, camera));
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
            if disk_v.norm() > 0.25 && !self.still() {
                self.fling = Some(disk_v);
            }
        }
        if response.clicked()
            && let Some(hit) = pointer.and_then(|p| self.hit(screen, p))
        {
            self.tried("click");
            match self.view {
                View::Map => self.go_to(hit, now),
                View::Picker => self.enter(hit, now),
            }
        }

        let hovered = response.hover_pos().and_then(|p| self.hit(screen, p));
        match self.view {
            View::Map => self.hovered = hovered,
            View::Picker => self.picker_hovered = hovered,
        }

        if response.hovered() {
            // Two-finger scrolling pans, measured from the center so the
            // speed doesn't depend on where the pointer is.
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            if scroll != Vec2::ZERO {
                let to = Disk::new((scroll.x / screen.r) as f64, (scroll.y / screen.r) as f64);
                if inside(to) {
                    self.tried("scroll");
                    self.glide = None;
                    self.fling = None;
                    let camera = self.camera_now();
                    self.move_camera(follow(camera, Disk::ZERO, to, camera));
                }
            }
            // Pinching (or Ctrl+wheel) steps one level in or out; out from
            // the root goes to the disk picker.
            if zoom != 1.0 {
                self.pinch += zoom.ln();
                if self.pinch.abs() > PINCH_STEP && now - self.last_step > 0.28 {
                    let into = self.pinch > 0.0;
                    self.pinch = 0.0;
                    self.last_step = now;
                    self.tried("pinch");
                    if into {
                        self.step_in(now);
                    } else {
                        self.step_out(now);
                    }
                }
            }
        }

        // Keys act on what's under the crosshair, and not while a dialog is open.
        if self.confirm_trash.is_some() || ui.ctx().memory(|m| m.focused().is_some()) {
            return;
        }
        let typed = |i: &egui::InputState, keys: &[&str]| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Text(t) if keys.contains(&t.as_str())))
        };
        let (help, deeper, higher) = ui.input(|i| {
            (
                typed(i, &["?"]),
                typed(i, &["+", "="]),
                typed(i, &["-", "−"]),
            )
        });
        if help {
            self.help = !self.help;
            self.dismiss_hint();
        }
        if self.help && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.help = false;
        }
        if deeper {
            self.step_in(now);
        }
        if higher {
            self.step_out(now);
        }
        let (up, home, back, open, trash, rescan, copy, escape) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Backspace) || i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::Home),
                (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
                    || i.pointer.button_pressed(egui::PointerButton::Extra1),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::F5),
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
                i.key_pressed(egui::Key::Escape),
            )
        });
        // Left and right go round: to the neighbouring folder in the same
        // parent, or the neighbouring disk in the picker.
        let (left, right, down) = ui.input(|i| {
            (
                !i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::ArrowDown),
            )
        });
        let turn = i64::from(right) - i64::from(left);
        let ctx = ui.ctx();
        if self.view == View::Picker {
            if turn != 0 {
                let n = self.places.len() as i64;
                let from = self.picker_focus().unwrap_or(self.here) as i64;
                let at = self.places[(from + turn).rem_euclid(n) as usize].at;
                self.glide_to(at, now, None);
            }
            if escape && self.map().is_some() {
                self.enter(self.here, now);
            }
            if home {
                self.glide_to(ORIGIN, now, None);
            }
            if open && let Some(i) = self.picker_focus() {
                self.enter(i, now);
            }
            return;
        }
        if up {
            self.step_out(now);
        }
        if down && let Some(largest) = self.map().and_then(|m| m.children(self.current).next()) {
            self.go_to(largest, now);
        }
        if turn != 0
            && let Some(map) = self.map()
            && let Some(parent) = map.parent(self.current)
        {
            let siblings = map.children(parent);
            let n = siblings.len() as i64;
            let i = (self.current - siblings.start) as i64;
            let next = siblings.start + (i + turn).rem_euclid(n) as usize;
            self.go_to(next, now);
        }
        if home {
            self.go_to(0, now);
        }
        if back && let Some(previous) = self.history.pop() {
            let target = self.map().unwrap().anchor(previous);
            self.glide_to(target, now, None);
        }
        if open {
            self.run(Action::Open, self.current, ctx, now);
        }
        if trash && self.current != 0 && !self.still_scanning(now) {
            self.confirm_trash = Some(self.current);
        }
        if rescan && !self.still_scanning(now) {
            self.rescan(0, ctx);
        }
        if copy {
            self.run(Action::CopyPath, self.current, ctx, now);
        }
    }

    /// Up one level, and from the root out to the disk picker.
    fn step_out(&mut self, now: f64) {
        if self.view == View::Picker {
            return;
        }
        match self.map().and_then(|m| m.parent(self.current)) {
            Some(p) => self.go_to(p, now),
            None => self.open_picker(now),
        }
    }

    /// Into what's under the pointer, or else the largest thing here; in
    /// the picker, into the place under the pointer or in the middle.
    fn step_in(&mut self, now: f64) {
        if self.view == View::Picker {
            if let Some(i) = self.picker_focus() {
                self.enter(i, now);
            }
            return;
        }
        let Some(map) = self.map() else { return };
        let target = self
            .hovered
            .filter(|&h| h != self.current)
            .or_else(|| map.children(self.current).next());
        if let Some(t) = target {
            self.go_to(t, now);
        }
    }

    /// Counts a way of moving around; two are enough to retire the hint.
    fn tried(&mut self, how: &'static str) {
        if self.hint {
            self.tried.insert(how);
            if self.tried.len() >= 2 {
                self.dismiss_hint();
            }
        }
    }

    /// Retires the first-run hint for good.
    fn dismiss_hint(&mut self) {
        if !self.hint {
            return;
        }
        self.hint = false;
        if let Some(marker) = hint_marker() {
            let _ = marker.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(marker, "");
        }
    }

    /// The "?" button in the corner, the list of gestures and keys above
    /// it, and the first-run hint along the bottom (when no toast needs
    /// the spot).
    fn show_help(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let ctx = ui.ctx().clone();
        let clicked = egui::Area::new(egui::Id::unique("help button"))
            .anchor(Align2::LEFT_BOTTOM, vec2(16.0, -14.0))
            .show(&ctx, |ui| {
                help_button(ui, theme)
                    .on_hover_text("Gestures and keys (?)")
                    .clicked()
            })
            .inner;
        if clicked {
            self.help = !self.help;
            self.dismiss_hint();
        }
        if self.help {
            egui::Area::new(egui::Id::unique("help"))
                .anchor(Align2::LEFT_BOTTOM, vec2(16.0, -52.0))
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(theme.disk)
                        .stroke(egui::Stroke::new(1.0, theme.rim))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("Getting around").font(style::bold(13.0)));
                            ui.add_space(4.0);
                            egui::Grid::new("help keys")
                                .num_columns(2)
                                .spacing(vec2(16.0, 4.0))
                                .show(ui, |ui| {
                                    for (what, does) in HELP {
                                        ui.label(egui::RichText::new(*what).size(12.0));
                                        ui.label(
                                            egui::RichText::new(*does)
                                                .size(12.0)
                                                .color(theme.text_muted),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                });
        }

        let blocked = self.toast.is_some() || self.busy.is_some() || self.help;
        let ready = self.map().is_some() || self.view == View::Picker;
        if !self.hint || blocked || !ready {
            return;
        }
        let mut close = false;
        egui::Area::new(egui::Id::unique("hint"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -18.0))
            .show(&ctx, |ui| {
                egui::Frame::NONE
                    .fill(theme.text)
                    .corner_radius(8)
                    .inner_margin(egui::Margin { left: 14, right: 10, top: 8, bottom: 8 })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.label(
                                egui::RichText::new(
                                    "Drag or scroll to explore. Click a folder to go there. Pinch to step in and out.",
                                )
                                .color(theme.disk),
                            );
                            let button = egui::Button::new(egui::RichText::new("Got it").color(theme.text))
                                .fill(theme.disk)
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(6);
                            close = ui.add(button).clicked();
                        });
                    });
            });
        if close {
            self.dismiss_hint();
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
        let place = &self.places[self.here];
        let (title, detail) = match &place.state {
            State::Failed(e) => (format!("Couldn't scan {}", place.name), e.clone()),
            _ => (
                place.name.clone(),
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
        if !matches!(place.state, State::Failed(_)) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

/// The round "?" in the corner. The mark is centered by its ink, not its
/// line box, which has room above for accents and would sit it low.
fn help_button(ui: &mut egui::Ui, theme: &Theme) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let look = ui.style().interact(&response);
    let painter = ui.painter();
    painter.rect(
        rect,
        6,
        look.bg_fill,
        look.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let galley = painter.layout_no_wrap("?".to_owned(), style::bold(13.0), theme.text_muted);
    let at = rect.center() - galley.mesh_bounds.center().to_vec2();
    painter.galley(at.round(), galley, theme.text_muted);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The gestures and keys behind "?".
const HELP: &[(&str, &str)] = &[
    ("Drag, or two-finger scroll", "Move around the map"),
    ("Throw", "Keep gliding"),
    ("Click", "Go to that folder or file"),
    ("Pinch, Ctrl+wheel, + and −", "One level in or out"),
    ("Backspace or ↑", "Up to the parent; at the top, all disks"),
    ("↓", "Into the largest folder or file here"),
    (
        "← and →",
        "The next folder round; in all disks, the next disk",
    ),
    ("The name at the top left", "All disks"),
    ("Home", "Back to the top of this disk"),
    ("Alt+←, mouse back button", "Back"),
    ("Ctrl+L, or the empty path bar", "Type a path"),
    (
        "Right-click",
        "Open, show in folder, terminal, copy path, rescan, trash",
    ),
    (
        "Enter / Delete",
        "Open / move to trash what's under the crosshair",
    ),
    ("Ctrl+C", "Copy its path"),
    ("F5", "Rescan this place"),
    ("Escape", "In all disks: back to where you were"),
];

/// Marks that the first-run hint has been seen: a file in heft's state folder.
fn hint_marker() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|h| h.join(".local/state")))?;
    Some(state.join("heft/hint-seen"))
}

fn path_field_id() -> egui::Id {
    egui::Id::unique("path field")
}

/// The place's name at the start of the path, with a chevron: it switches places.
fn place_button(ui: &mut egui::Ui, name: &str, theme: &Theme) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(name.to_owned(), style::bold(13.0), theme.text);
    let size = vec2(galley.size().x + 15.0, galley.size().y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let text_end = rect.left() + galley.size().x;
    painter.galley(rect.left_top(), galley, theme.text);
    let c = pos2(rect.right() - 5.0, rect.center().y + 0.5);
    let stroke = egui::Stroke::new(1.4, theme.text);
    painter.line(
        vec![
            c + vec2(-3.5, -1.75),
            c + vec2(0.0, 1.75),
            c + vec2(3.5, -1.75),
        ],
        stroke,
    );
    if response.hovered() {
        let y = rect.bottom() - 0.5;
        painter.line_segment(
            [pos2(rect.left(), y), pos2(text_end, y)],
            egui::Stroke::new(1.0, theme.text),
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Frees a map on another thread: a big one takes over 100 ms to free,
/// which would hold up a frame.
fn drop_later(map: Option<Arc<Map>>) {
    if let Some(map) = map {
        std::thread::spawn(move || drop(map));
    }
}

fn ease_in_out(t: f64) -> f64 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// Whether text drawn here is in the way of the crosshair.
fn covers(text: Rect, crosshair: Pos2) -> bool {
    text.expand2(vec2(8.0, 5.0)).contains(crosshair)
}

fn text_width(ui: &egui::Ui, text: &str, font: &FontId) -> f32 {
    ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    })
}

/// Shortens text with an ellipsis to fit a width (egui points).
fn fit(ui: &egui::Ui, text: &str, size: f32, width: f32) -> String {
    let font = FontId::proportional(size);
    let measure = |s: &str| text_width(ui, s, &font);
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

fn scheme_code(dark: Option<bool>) -> u8 {
    match dark {
        Some(true) => 1,
        Some(false) => 2,
        None => 0,
    }
}

/// Reloads theme.toml when it (or the base16 scheme it names) changes, so
/// a theme can be edited with heft open. Checks once a second; it's a few
/// file times.
fn watch_theme(send: Sender<ThemeFile>, ctx: egui::Context) {
    let Some(file) = theme::config_file() else {
        return;
    };
    let stamps = |file: &std::path::Path| -> Vec<Option<std::time::SystemTime>> {
        theme::sources(file)
            .iter()
            .map(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok())
            .collect()
    };
    std::thread::spawn(move || {
        let mut last = stamps(&file);
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let now = stamps(&file);
            if now == last {
                continue;
            }
            last = now;
            let theme = if file.exists() {
                theme::load(&file).map(Some)
            } else {
                Ok(None)
            };
            if send.send(theme).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
}

fn accent_code(accent: Option<[u8; 3]>) -> u32 {
    accent.map_or(0, |[r, g, b]| {
        1 << 24 | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
    })
}

/// Follows the desktop's light/dark setting and accent color while heft
/// runs. A plain poll: two small D-Bus calls every few seconds.
fn watch_desktop(
    scheme: Arc<AtomicU8>,
    accent: Arc<AtomicU32>,
    reduced_motion: Arc<AtomicBool>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let now = scheme_code(desktop::prefers_dark());
            let mut changed = scheme.swap(now, Ordering::Relaxed) != now;
            let now = accent_code(desktop::accent_color());
            changed |= accent.swap(now, Ordering::Relaxed) != now;
            reduced_motion.store(desktop::reduced_motion(), Ordering::Relaxed);
            if changed {
                ctx.request_repaint();
            }
        }
    });
}
