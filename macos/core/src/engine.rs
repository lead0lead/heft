//! Everything about the app that isn't AppKit: the places and their maps,
//! the camera and the gestures that move it, scans, and changes to a map.
//! One thread owns it; scans and changes run on others and come in when a
//! frame is drawn. Maps are shared, so a frame can draw one while a change
//! to it is worked out.

use std::collections::{HashMap, VecDeque};
use std::f64::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use heft_geom::hyper::{Disk, distance, follow, project, towards, unproject};
use heft_geom::{Edit, Map, ORIGIN, Polar, Settings};
use heft_scan::{Kind, Node, Options};

use crate::bundles;
use crate::mesh::{Mesh, Screen};
use crate::picker::{self, Caption, Place, State};
use crate::scene::{self, Label, Palette};

/// Glide timing: a base, plus this much per hyperbolic unit travelled, up to a cap.
const GLIDE_BASE: f64 = 0.28;
const GLIDE_PER_UNIT: f64 = 0.09;
const GLIDE_MAX: f64 = 0.9;
/// How much of a throw's speed is left after each 1/60 s.
const FRICTION: f64 = 0.93;
/// How far to spread two fingers (as a log of the zoom) to go one level.
const PINCH_LEVEL: f64 = 0.4;
/// A pinch let go beyond this share of the way carries on, else it goes back.
const PINCH_COMMIT: f64 = 0.3;
/// Seconds the map takes to fade in over the picker, or out of it.
const FADE: f64 = 0.26;
/// Steps back that are remembered.
const HISTORY: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Map,
    Picker,
}

/// What to do when a glide arrives.
#[derive(Clone, Debug, PartialEq)]
enum Then {
    /// By the place's id.
    Enter(u32),
    Picker,
}

struct Glide {
    from: Polar,
    /// Where the target appeared, seen from `from`.
    to: Disk,
    /// Set by the first frame that shows it.
    start: Option<f64>,
    duration: f64,
    /// Follows a gesture, so it starts at speed rather than from rest.
    moving: bool,
    then: Option<Then>,
    /// The folder it heads for, by name, so it can carry on when a scan
    /// redraws the map underneath it.
    aim: Option<Vec<String>>,
}

/// The map's opacity going from one value to the other.
struct Fade {
    start: Option<f64>,
    from: f32,
    to: f32,
}

/// Where a pinch is heading.
#[derive(Clone, Debug, PartialEq)]
enum Goal {
    Node(usize),
    Place(u32),
    Picker,
}

/// Two fingers on the trackpad: the camera follows them along the way to
/// the next level in or out.
#[derive(Default)]
struct Pinch {
    /// How far the fingers have spread, as a log of the zoom.
    spread: f64,
    leg: Option<Leg>,
    /// Went out to the picker; the rest of the gesture is ignored.
    spent: bool,
}

struct Leg {
    from: Polar,
    to: Disk,
    goal: Goal,
    inward: bool,
}

/// Something to tell the person about.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A folder was rescanned and is this many bytes bigger.
    Rescanned(String, i64),
    /// A folder couldn't be rescanned, and why.
    RescanFailed(String, String),
    /// Something asked for by path isn't in the last scan.
    NotInScan(String),
}

/// A change to a map, asked for by path: by the time it runs, another may
/// have changed the numbering.
enum Change {
    Rescan(PathBuf),
    /// Now in the Trash.
    Remove(PathBuf),
    /// Back from the Trash.
    Restore(PathBuf),
}

enum Message {
    /// A place's map, and whether the scan is done or this is a snapshot of it.
    Scanned(u32, u32, Result<Map, String>, bool),
    /// A finished change: the fresh map, the names of the folder to look at
    /// in it, what was cut out (to put back later), and what to say.
    Changed(
        u32,
        Option<(Map, Vec<String>)>,
        Option<(PathBuf, Node)>,
        Option<Event>,
    ),
}

pub type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Engine {
    pub places: Vec<Place>,
    /// The place whose map is shown, or was before the picker opened.
    pub here: usize,
    next_id: u32,
    pub view: View,
    pub screen: Screen,
    camera: Polar,
    picker_camera: Polar,
    /// The cell under the crosshair.
    pub current: usize,
    /// The cell (or in the picker, the place) under the pointer.
    pub hovered: Option<usize>,
    /// Where the camera was before, as names: they outlive a map.
    back: Vec<Vec<String>>,
    forward: Vec<Vec<String>>,
    glide: Option<Glide>,
    fade: Option<Fade>,
    /// Disk units per second the content keeps moving after a throw.
    fling: Option<Disk>,
    drag: Option<Disk>,
    pinch: Option<Pinch>,
    last_frame: f64,
    /// Less motion: glides and fades become cuts, and a throw stops where
    /// it's let go.
    pub still: bool,
    /// Whether to look inside bundles rather than showing each as a file.
    pub open_bundles: bool,
    /// Showing a saved scan rather than this Mac.
    pub saved: bool,
    /// Goes up whenever what's on screen may read differently.
    pub generation: u32,
    /// Scans started before this one are out of date.
    scan_round: u32,
    /// Somewhere asked for that isn't on screen yet: the place, and the
    /// names below it.
    pending: Option<(u32, Vec<String>)>,
    changes: VecDeque<Change>,
    changing: bool,
    /// What went to the Trash, to put it back into the map without a rescan.
    removed: HashMap<PathBuf, Node>,
    pub events: VecDeque<Event>,
    messages: (Sender<Message>, Receiver<Message>),
    wake: Wake,
}

/// What a frame shows.
#[derive(Default)]
pub struct Picture {
    pub mesh: Mesh,
    pub labels: Vec<Label>,
    pub captions: Vec<Caption>,
    pub hub: ([f32; 2], f32),
    pub map_alpha: f32,
    /// Another frame is due.
    pub moving: bool,
}

impl Engine {
    pub fn new(wake: Wake) -> Engine {
        Engine {
            places: Vec::new(),
            here: 0,
            next_id: 0,
            view: View::Map,
            screen: Screen {
                cx: 0.0,
                cy: 0.0,
                r: 1.0,
                scale: 1.0,
            },
            camera: ORIGIN,
            picker_camera: ORIGIN,
            current: 0,
            hovered: None,
            back: Vec::new(),
            forward: Vec::new(),
            glide: None,
            fade: None,
            fling: None,
            drag: None,
            pinch: None,
            last_frame: 0.0,
            still: false,
            open_bundles: false,
            saved: false,
            generation: 0,
            scan_round: 0,
            pending: None,
            changes: VecDeque::new(),
            changing: false,
            removed: HashMap::new(),
            events: VecDeque::new(),
            messages: channel(),
            wake,
        }
    }

    pub fn map(&self) -> Option<&Arc<Map>> {
        self.places.get(self.here)?.map.as_ref()
    }

    fn index(&self, id: u32) -> Option<usize> {
        self.places.iter().position(|p| p.id == id)
    }

    pub fn scanning(&self) -> bool {
        let here = self.places.get(self.here);
        here.is_some_and(|p| p.state == State::Scanning)
    }

    pub fn busy(&self) -> bool {
        self.changing
    }

    pub fn can_go_back(&self) -> bool {
        self.view == View::Map && !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        self.view == View::Map && !self.forward.is_empty()
    }

    fn touch(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    // Places

    fn add(&mut self, name: String, path: PathBuf, space: Option<(u64, u64)>) -> usize {
        self.places
            .push(Place::new(self.next_id, name, path, space));
        self.next_id += 1;
        picker::arrange(&mut self.places);
        self.touch();
        self.places.len() - 1
    }

    /// Offers a folder, such as Home, next to the disks.
    pub fn add_folder(&mut self, name: String, path: PathBuf) {
        if !self.places.iter().any(|p| p.path == path) {
            self.add(name, path, None);
        }
    }

    /// The disks as they are now. Places already there keep their maps.
    pub fn set_disks(&mut self, disks: Vec<(String, PathBuf, u64, u64)>) {
        if self.saved {
            return;
        }
        let here = self.places.get(self.here).map(|p| p.id);
        self.places
            .retain(|p| p.space.is_none() || disks.iter().any(|d| d.1 == p.path));
        for (name, path, total, used) in disks {
            match self.places.iter_mut().find(|p| p.path == path) {
                Some(p) => {
                    p.name = name;
                    p.space = Some((total, used));
                }
                None => {
                    self.add(name, path, Some((total, used)));
                }
            }
        }
        picker::arrange(&mut self.places);
        self.hovered = None;
        match here.map(|id| self.index(id)) {
            Some(Some(i)) => self.here = i,
            // The disk on screen was taken out.
            Some(None) => {
                self.stop();
                self.here = 0;
                self.reset();
                self.view = View::Picker;
                self.fade = None;
                self.picker_camera = ORIGIN;
            }
            None => {}
        }
        self.touch();
    }

    /// Shows a saved scan. Its other disks weren't scanned with it, and
    /// scanning them here would show this Mac instead, so they can't be opened.
    pub fn open_saved(&mut self, saved: heft_scan::Saved) {
        self.stop();
        self.saved = true;
        self.scan_round += 1;
        self.changes.clear();
        self.removed.clear();
        self.places.clear();
        for d in saved.disks {
            self.add(d.name, d.mount, Some((d.total, d.used)));
        }
        let homes = [Path::new("/Users"), Path::new("/home")];
        let home = saved.root.parent().is_some_and(|p| homes.contains(&p));
        let name = if home || saved.root == Path::new("/root") {
            "Home".to_owned()
        } else {
            name_of(&saved.root)
        };
        self.add_folder(name, saved.root.clone());
        let here = self.places.iter().position(|p| p.path == saved.root);
        self.here = here.unwrap_or(0);
        self.reset();
        self.view = View::Map;
        self.fade = None;
        self.pending = None;
        let place = &mut self.places[self.here];
        place.state = State::Scanning;
        let (id, round) = (place.id, self.scan_round);
        let (send, wake) = (self.messages.0.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let map = Map::from_scan(saved.tree, Settings::default());
            let _ = send.send(Message::Scanned(id, round, Ok(map), true));
            wake();
        });
    }

    /// Leaves a saved scan; places have to be added again.
    pub fn close_saved(&mut self) {
        self.stop();
        self.saved = false;
        self.scan_round += 1;
        self.places.clear();
        self.here = 0;
        self.reset();
        self.view = View::Map;
        self.fade = None;
        self.touch();
    }

    fn scan(&mut self, i: usize) {
        let place = &mut self.places[i];
        if self.saved || place.state == State::Scanning {
            return;
        }
        place.state = State::Scanning;
        let (id, path, round) = (place.id, place.path.clone(), self.scan_round);
        let (send, wake) = (self.messages.0.clone(), self.wake.clone());
        let open_bundles = self.open_bundles;
        self.touch();
        std::thread::spawn(move || {
            // The map grows while the scan runs: each snapshot is laid out
            // here, and the scan waits for none of it.
            let progress = |tree| {
                let map = Ok(lay_out(tree, open_bundles));
                let _ = send.send(Message::Scanned(id, round, map, false));
                wake();
            };
            let result = heft_scan::scan_live(&path, Options::default(), progress)
                .map(|tree| lay_out(tree, open_bundles))
                .map_err(|e| e.to_string());
            let _ = send.send(Message::Scanned(id, round, result, true));
            wake();
        });
    }

    /// Scans everything again from scratch: after looking inside bundles
    /// was turned on or off, or access to more folders was given.
    pub fn start_over(&mut self) {
        if self.saved || self.places.is_empty() {
            return;
        }
        self.scan_round += 1;
        self.changes.clear();
        self.removed.clear();
        for (i, p) in self.places.iter_mut().enumerate() {
            p.state = State::Idle;
            // The one on screen stays until its new map comes in.
            if i != self.here {
                p.map = None;
            }
        }
        self.scan(self.here);
    }

    fn scanned(&mut self, id: u32, round: u32, result: Result<Map, String>, last: bool) {
        let Some(i) = self.index(id).filter(|_| round == self.scan_round) else {
            if let Ok(map) = result {
                drop_later(map);
            }
            return;
        };
        self.touch();
        let map = match result {
            Ok(map) => Arc::new(map),
            Err(e) => {
                self.places[i].state = State::Failed(e);
                return;
            }
        };
        let before = self.places[i].map.replace(Arc::clone(&map));
        if last {
            self.places[i].state = State::Idle;
        }
        if i == self.here && self.view == View::Map {
            match &before {
                Some(before) => {
                    self.carry(before, &map);
                    self.settle();
                }
                None => {
                    self.set_camera(ORIGIN);
                    self.settle();
                }
            }
        } else if self.view == View::Picker
            && self.fade.is_none()
            && self.glide.is_none()
            && self.pinch.is_none()
            && distance(self.picker_camera, self.places[i].at) < 0.05
        {
            // Only opened if nobody has moved away meanwhile.
            self.show(i);
        }
        if let Some(before) = before {
            drop_later(before);
        }
    }

    /// Keeps the view steady when a newer map of the same place replaces
    /// the one on screen: the camera stays at the same spot in the same
    /// folder (as a share of its depth and angle), and a glide heads on for
    /// the folder it was going to.
    fn carry(&mut self, before: &Map, after: &Map) {
        let names = before.names(self.current);
        let node = standing(after, after.find(&names));
        let camera = if after.path(node).len() <= names.len() {
            after.anchor(node)
        } else if node == 0 {
            self.camera
        } else {
            let (old, new) = (&before.entries[self.current], &after.entries[node]);
            let depth = ((self.camera.rho - old.r0) / (old.r1 - old.r0)).clamp(0.0, 1.0);
            let into = (self.camera.theta - old.t0).rem_euclid(TAU);
            let angle = (into / (old.t1 - old.t0)).clamp(0.0, 1.0);
            Polar {
                rho: new.r0 + depth * (new.r1 - new.r0),
                theta: new.t0 + angle * (new.t1 - new.t0),
            }
        };
        // Node numbers belong to one map.
        self.hovered = None;
        if let Some(pinch) = &mut self.pinch {
            pinch.leg = None;
            pinch.spread = 0.0;
        }
        self.set_camera(camera);
        match self.glide.take() {
            Some(Glide {
                then: Some(then), ..
            }) => self.glide_to(ORIGIN, Some(then)),
            Some(Glide { aim: Some(aim), .. }) => {
                let target = standing(after, after.find(&aim));
                self.glide_to(after.anchor(target), None);
                self.glide.as_mut().unwrap().aim = Some(aim);
            }
            _ => {}
        }
    }

    /// Forgets where the view was, for a different map.
    fn reset(&mut self) {
        self.camera = ORIGIN;
        self.current = 0;
        self.hovered = None;
        self.back.clear();
        self.forward.clear();
        self.touch();
    }

    /// Ends whatever is moving the view.
    fn stop(&mut self) {
        self.glide = None;
        self.fling = None;
        self.drag = None;
        self.pinch = None;
    }

    /// Puts a place's map on screen, centered on its root, fading in over the picker.
    fn show(&mut self, i: usize) {
        self.here = i;
        self.stop();
        self.reset();
        self.fade = Some(Fade {
            start: None,
            from: 0.0,
            to: 1.0,
        });
    }

    /// Back out of the map to the picker: to the root first, then the map
    /// fades and the view pulls back to the middle. From the root, the
    /// place's disc looks just like the map's root disc.
    pub fn open_picker(&mut self) {
        if self.view != View::Map || self.map().is_none() || self.fade.is_some() {
            return;
        }
        if distance(self.camera, ORIGIN) > 0.02 {
            self.glide_to(ORIGIN, Some(Then::Picker));
            return;
        }
        self.stop();
        self.view = View::Picker;
        self.picker_camera = self.places[self.here].at;
        self.hovered = None;
        self.fade = Some(Fade {
            start: None,
            from: 1.0,
            to: 0.0,
        });
        self.touch();
    }

    /// From the picker, into a place.
    pub fn enter(&mut self, i: usize) {
        if self.view == View::Picker
            && let Some(p) = self.places.get(i)
        {
            self.glide_to(p.at, Some(Then::Enter(p.id)));
        }
    }

    fn arrived(&mut self, then: Then) {
        match then {
            Then::Picker => self.open_picker(),
            Then::Enter(id) => {
                let Some(i) = self.index(id) else { return };
                if self.places[i].map.is_some() {
                    self.show(i);
                } else if self.saved {
                    self.places[i].state = State::Failed("Not in this saved scan".to_owned());
                    self.touch();
                } else {
                    self.scan(i);
                }
            }
        }
    }

    // Moving around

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
                self.picker_camera = Polar {
                    rho: c.rho.min(picker::limit(&self.places)),
                    theta: c.theta,
                }
            }
        }
    }

    /// Moves the map's camera, without letting it drift off past the outermost cells.
    fn set_camera(&mut self, c: Polar) {
        let Some(map) = self.map() else { return };
        let under = map.locate(c);
        self.camera = Polar {
            rho: c.rho.min(map.entries[under].r1 + 1.0),
            theta: c.theta,
        };
        self.current = under;
    }

    fn glide_to(&mut self, target: Polar, then: Option<Then>) {
        self.stop();
        let from = self.camera_now();
        let units = distance(from, target);
        self.glide = Some(Glide {
            from,
            to: project(target, from),
            start: None,
            duration: if self.still {
                0.0
            } else {
                (GLIDE_BASE + GLIDE_PER_UNIT * units).min(GLIDE_MAX)
            },
            moving: false,
            then,
            aim: None,
        });
    }

    fn glide_to_node(&mut self, node: usize) {
        let Some(map) = self.map() else { return };
        let node = standing(map, node);
        let (target, aim) = (map.anchor(node), map.names(node));
        self.glide_to(target, None);
        self.glide.as_mut().unwrap().aim = Some(aim);
    }

    /// Remembers the folder on screen for Back.
    fn leave(&mut self) {
        let Some(names) = self.map().map(|m| m.names(self.current)) else {
            return;
        };
        if self.back.last() != Some(&names) {
            self.back.push(names);
        }
        if self.back.len() > HISTORY {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    pub fn go_to(&mut self, node: usize) {
        if self.view != View::Map || self.map().is_none_or(|m| node >= m.entries.len()) {
            return;
        }
        if node != self.current {
            self.leave();
        }
        self.glide_to_node(node);
    }

    pub fn go_back(&mut self) {
        if !self.can_go_back() {
            return;
        }
        let map = self.map().unwrap();
        let (names, node) = (map.names(self.current), map.find(self.back.last().unwrap()));
        self.back.pop();
        self.forward.push(names);
        self.glide_to_node(node);
    }

    pub fn go_forward(&mut self) {
        if !self.can_go_forward() {
            return;
        }
        let map = self.map().unwrap();
        let names = map.names(self.current);
        let node = map.find(self.forward.last().unwrap());
        self.forward.pop();
        self.back.push(names);
        self.glide_to_node(node);
    }

    /// Up one level, and from the root out to the picker.
    pub fn step_out(&mut self) {
        if self.view == View::Picker {
            return;
        }
        match self.map().and_then(|m| m.parent(self.current)) {
            Some(p) => self.go_to(p),
            None => self.open_picker(),
        }
    }

    /// Into the largest thing here, or in the picker, the place in the middle.
    pub fn step_in(&mut self) {
        match self.inner_goal(None) {
            Some(Goal::Node(n)) => self.go_to(n),
            Some(Goal::Place(id)) => {
                if let Some(i) = self.index(id) {
                    self.enter(i);
                }
            }
            _ => {}
        }
    }

    /// Round to the neighbouring folder in the same parent, or the
    /// neighbouring disk in the picker.
    pub fn turn(&mut self, by: i64) {
        let round = |i: usize, n: usize| (i as i64 + by).rem_euclid(n as i64) as usize;
        if self.view == View::Picker {
            if !self.places.is_empty() {
                let from = self.focus().unwrap_or(self.here);
                let at = self.places[round(from, self.places.len())].at;
                self.hovered = None;
                self.glide_to(at, None);
            }
            return;
        }
        let Some(map) = self.map() else { return };
        if let Some(parent) = map.parent(self.current) {
            let siblings = map.children(parent);
            // Largest first, so the empty ones come last.
            let n = map.entries[siblings.clone()].partition_point(|e| e.size > 0);
            let i = round(self.current - siblings.start, n.max(1));
            self.go_to(siblings.start + i);
        }
    }

    /// The top of the place on screen, or the middle of the picker.
    pub fn go_to_top(&mut self) {
        match self.view {
            View::Map => self.go_to(0),
            View::Picker => self.glide_to(ORIGIN, None),
        }
    }

    /// From the picker, back to the map it was opened from.
    pub fn leave_picker(&mut self) {
        if self.map().is_some() {
            self.enter(self.here);
        }
    }

    /// The place the picker describes: under the pointer, or in the middle.
    pub fn focus(&self) -> Option<usize> {
        self.hovered
            .or_else(|| picker::centered(&self.places, self.picker_camera))
    }

    /// Goes to a path: a glide within the place on screen, or out through
    /// the picker to the place it's in, scanning that first if needed. A
    /// folder in no place at all becomes one of its own.
    pub fn go_to_path(&mut self, path: &Path) {
        if self.saved && self.locate(path).is_none() {
            self.events.push_back(Event::NotInScan(name_of(path)));
            return;
        }
        let (i, names) = self.locate(path).unwrap_or_else(|| {
            let i = self.add(name_of(path), path.to_owned(), None);
            (i, Vec::new())
        });
        self.pending = Some((self.places[i].id, names));
        match (self.view, self.map().is_some()) {
            (View::Map, true) if i == self.here => self.settle(),
            (View::Map, true) => self.open_picker(),
            (View::Map, false) => {
                self.here = i;
                self.reset();
                if self.places[i].map.is_some() {
                    self.settle();
                } else {
                    self.scan(i);
                }
            }
            (View::Picker, _) => self.enter(i),
        }
    }

    /// The place a path is in (the deepest one, so Home wins over the disk
    /// it's on), and the names below the place's folder.
    fn locate(&self, path: &Path) -> Option<(usize, Vec<String>)> {
        let (i, place) = self
            .places
            .iter()
            .enumerate()
            .filter(|(_, p)| path.starts_with(&p.path))
            .max_by_key(|(_, p)| p.path.components().count())?;
        let below = path.strip_prefix(&place.path).ok()?;
        let names = below.components();
        let names = names.map(|c| c.as_os_str().to_string_lossy().into_owned());
        Some((i, names.collect()))
    }

    /// Once the place asked for is on screen, glides to the path in it, or
    /// as near as the last scan knows.
    fn settle(&mut self) {
        let Some((id, names)) = self.pending.take() else {
            return;
        };
        if self.index(id) != Some(self.here) {
            return;
        }
        let Some(map) = self.map().cloned() else {
            return;
        };
        let node = map.find(&names);
        let found = map.path(node).len() - 1;
        if found < names.len() {
            if self.scanning() {
                // It may still turn up; the last snapshot decides.
                self.pending = Some((id, names));
                return;
            }
            // A folder inside a bundle ends at the bundle.
            if map.entries[node].kind == Kind::Dir {
                self.events
                    .push_back(Event::NotInScan(names[found].clone()));
            }
        }
        self.go_to(node);
    }

    // Gestures

    fn at(&self, x: f32, y: f32) -> Disk {
        let s = self.screen;
        Disk::new(((x - s.cx) / s.r) as f64, ((y - s.cy) / s.r) as f64)
    }

    /// The cell (or in the picker, the place) drawn at a point, if any.
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let z = self.at(x, y);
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

    pub fn hover(&mut self, point: Option<(f32, f32)>) {
        self.hovered = point
            .filter(|_| self.fade.is_none())
            .and_then(|(x, y)| self.hit(x, y));
    }

    pub fn click(&mut self, x: f32, y: f32) {
        if self.fade.is_some() {
            return;
        }
        self.pending = None;
        match (self.hit(x, y), self.view) {
            (Some(node), View::Map) => self.go_to(node),
            (Some(i), View::Picker) => self.enter(i),
            (None, _) => {}
        }
    }

    pub fn drag_begin(&mut self, x: f32, y: f32) {
        if self.fade.is_none() {
            self.stop();
            self.pending = None;
            self.drag = Some(self.at(x, y));
        }
    }

    pub fn drag_to(&mut self, x: f32, y: f32) {
        let Some(last) = self.drag else { return };
        let z = self.at(x, y);
        if inside(z) && inside(last) {
            let camera = self.camera_now();
            self.move_camera(follow(unproject(last, camera), last, z, camera));
        }
        self.drag = Some(z);
    }

    /// Lets go at a speed in points per second: a pause before letting go
    /// means "put it here", not "throw it".
    pub fn drag_end(&mut self, vx: f32, vy: f32) {
        if self.drag.take().is_none() {
            return;
        }
        let v = Disk::new((vx / self.screen.r) as f64, (vy / self.screen.r) as f64);
        if v.norm() > 0.25 && !self.still {
            self.fling = Some(v);
        }
    }

    /// Two fingers moving over the trackpad, and the momentum macOS adds
    /// after them. Measured from the center, so the speed doesn't depend on
    /// where the pointer is.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let to = Disk::new((dx / self.screen.r) as f64, (dy / self.screen.r) as f64);
        if self.fade.is_some() || !inside(to) {
            return;
        }
        self.stop();
        self.pending = None;
        let camera = self.camera_now();
        self.move_camera(follow(camera, Disk::ZERO, to, camera));
    }

    /// Fingers came to rest on the trackpad: stops what's moving by itself.
    pub fn halt(&mut self) {
        self.fling = None;
        if self.glide.as_ref().is_some_and(|g| g.then.is_none()) {
            self.glide = None;
        }
    }

    pub fn pinch_begin(&mut self) {
        if self.fade.is_none() {
            self.stop();
            self.pending = None;
            self.pinch = Some(Pinch::default());
        }
    }

    /// Spreads the fingers by a zoom factor's log, over a point.
    pub fn pinch_by(&mut self, amount: f64, x: f32, y: f32) {
        let Some(mut pinch) = self.pinch.take() else {
            return;
        };
        pinch.spread += amount;
        // Several levels can go by in one event, though hardly more than one.
        while !pinch.spent && self.follow_pinch(&mut pinch, x, y) {}
        self.pinch = Some(pinch);
    }

    /// Moves the camera to where the fingers are; true if that finished a level.
    fn follow_pinch(&mut self, pinch: &mut Pinch, x: f32, y: f32) -> bool {
        let inward = pinch.spread > 0.0;
        if pinch.leg.as_ref().is_some_and(|l| l.inward != inward) {
            let from = pinch.leg.take().unwrap().from;
            self.move_camera(from);
        }
        if pinch.leg.is_none() {
            if pinch.spread.abs() < 0.02 {
                return false;
            }
            let goal = if inward {
                self.inner_goal(self.hit(x, y))
            } else {
                self.outer_goal()
            };
            let Some(goal) = goal else {
                pinch.spread = 0.0;
                return false;
            };
            let from = self.camera_now();
            let to = project(self.goal_at(&goal), from);
            pinch.leg = Some(Leg {
                from,
                to,
                goal,
                inward,
            });
        }
        let leg = pinch.leg.as_ref().unwrap();
        let t = pinch.spread.abs() / PINCH_LEVEL;
        self.move_camera(unproject(towards(leg.to, t.min(1.0)), leg.from));
        if t < 1.0 {
            return false;
        }
        let leg = pinch.leg.take().unwrap();
        pinch.spread -= PINCH_LEVEL.copysign(pinch.spread);
        match leg.goal {
            Goal::Node(_) => self.remember(leg.from),
            Goal::Picker => {
                pinch.spent = true;
                self.open_picker();
            }
            Goal::Place(id) => {
                pinch.spent = true;
                self.arrived(Then::Enter(id));
            }
        }
        true
    }

    /// Lets go: on to the next level if it was well on its way, else back.
    pub fn pinch_end(&mut self) {
        let Some(pinch) = self.pinch.take() else {
            return;
        };
        if pinch.spent {
            // The place it went into may have come in meanwhile.
            let near = |p: &Place| distance(self.picker_camera, p.at) < 0.05 && p.map.is_some();
            if self.view == View::Picker
                && self.fade.is_none()
                && let Some(i) = self.places.iter().position(near)
            {
                self.show(i);
            }
            return;
        }
        let Some(leg) = pinch.leg else { return };
        let done = pinch.spread.abs() / PINCH_LEVEL;
        if done < PINCH_COMMIT {
            self.glide_to(leg.from, None);
        } else {
            match leg.goal {
                Goal::Node(n) => {
                    self.remember(leg.from);
                    self.glide_to_node(n);
                }
                Goal::Picker => self.open_picker(),
                Goal::Place(id) => {
                    let target = self.goal_at(&Goal::Place(id));
                    self.glide_to(target, Some(Then::Enter(id)));
                }
            }
        }
        if let Some(g) = &mut self.glide {
            g.moving = true;
        }
    }

    /// Remembers where a pinch started for Back.
    fn remember(&mut self, from: Polar) {
        let Some(map) = self.map() else { return };
        let (start, now) = (map.locate(from), self.current);
        self.current = start;
        self.leave();
        self.current = now;
    }

    /// One level in: what's under the pointer, or else the largest thing here.
    fn inner_goal(&self, under: Option<usize>) -> Option<Goal> {
        if self.view == View::Picker {
            let i = under.or_else(|| self.focus())?;
            return Some(Goal::Place(self.places[i].id));
        }
        let map = self.map()?;
        under
            .filter(|n| !map.path(self.current).contains(n))
            .or_else(|| map.children(self.current).next())
            .filter(|&n| map.entries[n].size > 0)
            .map(Goal::Node)
    }

    fn outer_goal(&self) -> Option<Goal> {
        if self.view == View::Picker {
            return None;
        }
        let map = self.map()?;
        Some(map.parent(self.current).map_or(Goal::Picker, Goal::Node))
    }

    fn goal_at(&self, goal: &Goal) -> Polar {
        match goal {
            Goal::Node(n) => self.map().map_or(ORIGIN, |m| m.anchor(*n)),
            Goal::Place(id) => self.index(*id).map_or(ORIGIN, |i| self.places[i].at),
            Goal::Picker => ORIGIN,
        }
    }

    // Changes to a map

    /// The folder an entry is on disk.
    pub fn path(&self, node: usize) -> PathBuf {
        let Some(place) = self.places.get(self.here) else {
            return PathBuf::new();
        };
        let mut path = place.path.clone();
        if let Some(map) = &place.map {
            path.extend(map.names(node));
        }
        path
    }

    /// Scans a folder again and swaps in what's there now.
    pub fn rescan(&mut self, path: PathBuf) {
        self.change(Change::Rescan(path));
    }

    /// Takes something that's now in the Trash out of the map.
    pub fn remove(&mut self, path: PathBuf) {
        self.change(Change::Remove(path));
    }

    /// Puts something back that came out of the Trash.
    pub fn restore(&mut self, path: PathBuf) {
        self.change(Change::Restore(path));
    }

    fn change(&mut self, change: Change) {
        if !self.saved {
            self.changes.push_back(change);
            self.next_change();
        }
    }

    /// Starts the next change, one at a time: each works on the map the one
    /// before it left. They wait for a scan, which would undo them.
    fn next_change(&mut self) {
        while !self.changing
            && let Some(change) = self.changes.front()
        {
            let (Change::Rescan(path) | Change::Remove(path) | Change::Restore(path)) = change;
            let path = path.clone();
            let Some((i, names)) = self.locate(&path) else {
                self.changes.pop_front();
                continue;
            };
            if self.places[i].state == State::Scanning {
                return;
            }
            let change = self.changes.pop_front().unwrap();
            let Some(map) = self.places[i].map.clone() else {
                continue;
            };
            let node = map.find(&names);
            let known = map.path(node).len() - 1 == names.len();
            let mut keep = if i == self.here {
                map.names(self.current)
            } else {
                Vec::new()
            };
            let edit = match change {
                Change::Rescan(_) if !known => None,
                Change::Rescan(_) => Some(None),
                Change::Remove(_) if known && node != 0 => {
                    if keep.starts_with(&names) {
                        keep = names[..names.len() - 1].to_vec();
                    }
                    Some(Some(Edit::Remove(node)))
                }
                Change::Remove(_) => None,
                Change::Restore(_) => {
                    let Some(kept) = self.removed.remove(&path) else {
                        // Scanned again since; the folder it's in knows best.
                        if let Some(parent) = path.parent() {
                            self.changes.push_front(Change::Rescan(parent.to_owned()));
                        }
                        continue;
                    };
                    let parent = map.find(&names[..names.len().saturating_sub(1)]);
                    keep = map.names(parent);
                    keep.push(kept.name.to_string_lossy().into_owned());
                    Some(Some(Edit::Insert(parent, kept)))
                }
            };
            let Some(edit) = edit else { continue };
            self.changing = true;
            self.touch();
            let id = self.places[i].id;
            let (send, wake) = (self.messages.0.clone(), self.wake.clone());
            let open_bundles = self.open_bundles;
            std::thread::spawn(move || {
                let message = match edit {
                    None => rescanned(id, &map, node, &path, keep, open_bundles),
                    Some(edit) => {
                        let removed = match edit {
                            Edit::Remove(n) => Some((path, map.subtree(n))),
                            _ => None,
                        };
                        let map = Map::from_scan(map.edited(edit), Settings::default());
                        Message::Changed(id, Some((map, keep)), removed, None)
                    }
                };
                let _ = send.send(message);
                wake();
            });
        }
    }

    /// Takes a fresh map from a change; if it's the place on screen, looks
    /// at the same folder in it, or as near as still exists.
    fn changed(&mut self, id: u32, fresh: Option<(Map, Vec<String>)>) {
        let Some((i, (map, keep))) = self.index(id).zip(fresh) else {
            return;
        };
        let map = Arc::new(map);
        let before = self.places[i].map.replace(Arc::clone(&map));
        if i == self.here && self.view == View::Map {
            let gone = before
                .as_ref()
                .is_some_and(|b| b.names(self.current) != keep);
            if gone || before.is_none() {
                self.stop();
                self.hovered = None;
                self.set_camera(map.anchor(standing(&map, map.find(&keep))));
            } else if let Some(before) = &before {
                self.carry(before, &map);
            }
        }
        if let Some(before) = before {
            drop_later(before);
        }
    }

    fn receive(&mut self) {
        while let Ok(message) = self.messages.1.try_recv() {
            match message {
                Message::Scanned(id, round, result, last) => self.scanned(id, round, result, last),
                Message::Changed(id, map, removed, event) => {
                    self.changing = false;
                    self.changed(id, map);
                    self.removed.extend(removed);
                    self.events.extend(event);
                    self.touch();
                }
            }
        }
        self.next_change();
    }

    // Drawing

    /// Moves everything on to `now` (seconds, on any steady clock) and
    /// draws it.
    pub fn frame(&mut self, now: f64, screen: Screen, palette: &Palette, out: &mut Picture) {
        self.screen = screen;
        let dt = (now - self.last_frame).clamp(0.0, 0.05);
        self.last_frame = now;
        self.receive();
        out.map_alpha = self.step(now, dt);
        out.moving = self.glide.is_some() || self.fling.is_some() || self.fade.is_some();
        self.draw(palette, out);
    }

    /// Moves what's moving; returns the map's opacity.
    fn step(&mut self, now: f64, dt: f64) -> f32 {
        let mut alpha = if self.view == View::Map { 1.0 } else { 0.0 };
        if let Some(f) = &mut self.fade {
            let start = *f.start.get_or_insert(now);
            let t = if self.still {
                1.0
            } else {
                ((now - start) / FADE).min(1.0)
            };
            alpha = f.from + (f.to - f.from) * ease_in_out(t) as f32;
            if t >= 1.0 {
                let into_map = f.to > 0.5;
                self.fade = None;
                self.touch();
                if into_map {
                    self.view = View::Map;
                    self.settle();
                } else if let Some(i) = self.pending.as_ref().and_then(|p| self.index(p.0)) {
                    self.enter(i);
                } else {
                    self.glide_to(ORIGIN, None);
                }
            }
        }
        if let Some(g) = &mut self.glide {
            let start = *g.start.get_or_insert(now);
            let t = if g.duration > 0.0 {
                ((now - start) / g.duration).min(1.0)
            } else {
                1.0
            };
            let eased = if g.moving {
                1.0 - (1.0 - t).powi(3)
            } else {
                ease_in_out(t)
            };
            let c = unproject(towards(g.to, eased), g.from);
            self.move_camera(c);
            if t >= 1.0
                && let Some(then) = self.glide.take().and_then(|g| g.then)
            {
                self.arrived(then);
            }
        }
        if let Some(v) = self.fling {
            let c = unproject(Disk::new(-v.x * dt, -v.y * dt), self.camera_now());
            self.move_camera(c);
            let v = v.scale(FRICTION.powf(dt * 60.0));
            self.fling = (v.norm() > 0.02).then_some(v);
        }
        alpha
    }

    fn draw(&self, palette: &Palette, out: &mut Picture) {
        out.mesh.clear();
        out.labels.clear();
        out.captions.clear();
        let s = self.screen;
        let rim: Vec<[f32; 2]> = (0..=360)
            .map(|i| {
                let (sin, cos) = (i as f32).to_radians().sin_cos();
                [s.cx + s.r * cos, s.cy + s.r * sin]
            })
            .collect();
        out.mesh
            .band(&vec![[s.cx, s.cy]; rim.len()], &rim, palette.disk);
        let resting = self.glide.is_none()
            && self.fling.is_none()
            && self.drag.is_none()
            && self.pinch.is_none()
            && self.fade.is_none();
        if self.view == View::Picker || self.fade.is_some() {
            out.hub = picker::draw(
                &self.places,
                self.picker_camera,
                s,
                palette,
                1.0 - out.map_alpha,
                &mut out.mesh,
                &mut out.captions,
            );
            if let Some(i) = self.hovered.filter(|_| resting) {
                let place = &self.places[i];
                picker::outline(place, self.picker_camera, s, palette.text, &mut out.mesh);
            }
        }
        if let Some(map) = self.map().filter(|_| out.map_alpha > 0.0) {
            scene::draw(
                map,
                self.camera,
                s,
                palette,
                out.map_alpha,
                &mut out.mesh,
                &mut out.labels,
            );
            if self.view == View::Map && self.fade.is_none() {
                let mut outline = |node, color, width| {
                    scene::outline(map, node, self.camera, s, color, width, &mut out.mesh);
                };
                outline(self.current, palette.text_muted, 1.5);
                if let Some(node) = self.hovered.filter(|_| resting) {
                    outline(node, palette.text, 2.0);
                }
            }
        }
        out.mesh.polyline(rim, palette.rim, 1.0);
    }
}

/// An entry the camera can be on: itself, or the first folder around it
/// that takes up space. Empty folders use no blocks on APFS, so they have
/// no width on the map.
fn standing(map: &Map, mut node: usize) -> usize {
    while let Some(parent) = map.parent(node).filter(|_| map.entries[node].size == 0) {
        node = parent;
    }
    node
}

/// A folder's fresh contents in its place's map.
fn rescanned(
    id: u32,
    map: &Map,
    node: usize,
    path: &Path,
    keep: Vec<String>,
    open_bundles: bool,
) -> Message {
    let name = name_of(path);
    match heft_scan::scan(path, Options::default()) {
        Ok(mut tree) => {
            if !open_bundles {
                bundles::close(&mut tree);
            }
            let grown = tree.disk as i64 - map.entries[node].size as i64;
            let tree = if node == 0 {
                tree
            } else {
                map.edited(Edit::Replace(node, tree))
            };
            let fresh = Map::from_scan(tree, Settings::default());
            let event = Event::Rescanned(name, grown);
            Message::Changed(id, Some((fresh, keep)), None, Some(event))
        }
        Err(e) => {
            let event = Event::RescanFailed(name, e.to_string());
            Message::Changed(id, None, None, Some(event))
        }
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn lay_out(mut tree: Node, open_bundles: bool) -> Map {
    if !open_bundles {
        bundles::close(&mut tree);
    }
    Map::from_scan(tree, Settings::default())
}

/// Frees a map on another thread: a big one takes over 100 ms, which would
/// hold up a frame.
fn drop_later(map: impl Send + 'static) {
    std::thread::spawn(move || drop(map));
}

/// Far enough from the rim for a drag to make sense.
fn inside(z: Disk) -> bool {
    z.norm2() < 0.97 * 0.97
}

fn ease_in_out(t: f64) -> f64 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::tests::{PALETTE, SCREEN};
    use std::time::{Duration, Instant};

    struct Bench {
        engine: Engine,
        picture: Picture,
        now: f64,
    }

    impl Bench {
        /// An engine with a folder on disk scanned: a (3 files), b/inner (1 big one), c.
        fn new(dir: &Path) -> Bench {
            for (path, size) in [
                ("a/one", 60_000),
                ("a/two", 50_000),
                ("a/three", 40_000),
                ("b/inner/big", 400_000),
                ("c", 90_000),
            ] {
                let path = dir.join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, vec![1u8; size]).unwrap();
            }
            let mut engine = Engine::new(Arc::new(|| {}));
            engine.add_folder("Home".into(), dir.to_owned());
            engine.go_to_path(dir);
            let mut bench = Bench {
                engine,
                picture: Picture::default(),
                now: 10.0,
            };
            bench.wait(|e| e.map().is_some() && !e.scanning());
            bench
        }

        fn frame(&mut self) {
            self.now += 1.0 / 60.0;
            let out = &mut self.picture;
            self.engine.frame(self.now, SCREEN, &PALETTE, out);
        }

        fn wait(&mut self, done: impl Fn(&Engine) -> bool) {
            let start = Instant::now();
            while !done(&self.engine) || self.picture.moving {
                assert!(start.elapsed() < Duration::from_secs(20), "never got there");
                self.frame();
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        fn rest(&mut self) {
            self.frame();
            self.wait(|_| true);
        }

        fn here(&self) -> String {
            self.engine
                .map()
                .unwrap()
                .names(self.engine.current)
                .join("/")
        }

        fn node(&self, path: &str) -> usize {
            let names: Vec<String> = path.split('/').map(str::to_owned).collect();
            self.engine.map().unwrap().find(&names)
        }
    }

    #[test]
    fn glides_and_goes_back_and_forward() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = Bench::new(dir.path());
        b.engine.go_to(b.node("b/inner"));
        b.rest();
        assert_eq!(b.here(), "b/inner");
        b.engine.step_out();
        b.rest();
        assert_eq!(b.here(), "b");
        b.engine.go_back();
        b.rest();
        assert_eq!(b.here(), "b/inner");
        b.engine.go_back();
        b.rest();
        assert_eq!((b.here().as_str(), b.engine.can_go_back()), ("", false));
        b.engine.go_forward();
        b.rest();
        assert_eq!(b.here(), "b/inner");
        b.engine.go_to_top();
        b.engine.still = true;
        b.engine.go_to(b.node("a"));
        b.frame();
        assert_eq!(b.here(), "a", "less motion cuts straight there");
    }

    #[test]
    fn a_pinch_follows_the_fingers_and_can_change_its_mind() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = Bench::new(dir.path());
        let away = (-10_000.0, 0.0);
        b.engine.pinch_begin();
        b.engine.pinch_by(0.5 * PINCH_LEVEL, away.0, away.1);
        let half = distance(b.engine.camera, ORIGIN);
        let whole = distance(b.engine.map().unwrap().anchor(b.node("b")), ORIGIN);
        assert!((half - whole / 2.0).abs() < 1e-6);
        b.engine.pinch_by(-0.4 * PINCH_LEVEL, away.0, away.1);
        b.engine.pinch_end();
        b.rest();
        assert_eq!((b.here().as_str(), b.engine.can_go_back()), ("", false));
        // Two levels in one go, then out and out into the picker.
        b.engine.pinch_begin();
        b.engine.pinch_by(2.1 * PINCH_LEVEL, away.0, away.1);
        b.engine.pinch_end();
        b.rest();
        assert_eq!(b.here(), "b/inner");
        b.engine.pinch_begin();
        b.engine.pinch_by(-3.2 * PINCH_LEVEL, away.0, away.1);
        b.engine.pinch_end();
        b.rest();
        assert_eq!(b.engine.view, View::Picker);
        b.engine.leave_picker();
        b.rest();
        assert_eq!(b.engine.view, View::Map);
    }

    #[test]
    fn dragging_throws_and_a_touch_stops_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = Bench::new(dir.path());
        b.engine.drag_begin(450.0, 400.0);
        b.engine.drag_to(420.0, 380.0);
        b.engine.drag_end(-900.0, 0.0);
        b.frame();
        b.frame();
        assert!(b.picture.moving);
        b.engine.halt();
        let at = b.engine.camera;
        b.frame();
        assert_eq!(b.engine.camera, at);
        assert!(at.rho > 0.05);
    }

    #[test]
    fn trash_undo_and_rescan_keep_the_map_right() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = Bench::new(dir.path());
        let before = b.engine.map().unwrap().root().size;
        b.engine.go_to(b.node("b/inner"));
        b.rest();
        let (item, away) = (dir.path().join("b/inner"), dir.path().join("../moved"));
        let away = away.with_file_name(format!(
            "{}-moved",
            dir.path().file_name().unwrap().display()
        ));
        std::fs::rename(&item, &away).unwrap();
        b.engine.remove(item.clone());
        b.wait(|e| !e.busy());
        // The folder left behind may be empty, and then has no width.
        assert!(["b", ""].contains(&b.here().as_str()));
        assert!(b.engine.map().unwrap().root().size < before);
        std::fs::rename(&away, &item).unwrap();
        b.engine.restore(item);
        b.wait(|e| !e.busy());
        assert_eq!(b.here(), "b/inner");
        assert_eq!(b.engine.map().unwrap().root().size, before);
        // Two at once are done one after the other.
        std::fs::write(dir.path().join("a/four"), vec![1u8; 200_000]).unwrap();
        std::fs::write(dir.path().join("b/five"), vec![1u8; 200_000]).unwrap();
        b.engine.rescan(dir.path().join("a"));
        b.engine.rescan(dir.path().join("b"));
        b.wait(|e| !e.busy());
        assert_eq!(b.here(), "b/inner");
        assert_eq!(b.engine.map().unwrap().root().files, 7);
        assert!(
            matches!(&b.engine.events[0], Event::Rescanned(n, grown) if n == "a" && *grown > 190_000)
        );
    }

    #[test]
    fn disks_come_and_go_without_losing_the_map() {
        let (dir, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(other.path().join("song"), vec![1u8; 50_000]).unwrap();
        let mut b = Bench::new(dir.path());
        let stick = ("Stick".to_owned(), other.path().to_owned(), 1000, 400);
        b.engine.set_disks(vec![stick]);
        assert_eq!(b.engine.places.len(), 2);
        b.engine.go_to_path(&other.path().join("song"));
        b.wait(|e| e.here == 1 && e.view == View::Map && e.map().is_some());
        b.rest();
        assert_eq!(b.here(), "song");
        b.engine.set_disks(Vec::new());
        b.frame();
        assert_eq!((b.engine.view, b.engine.places.len()), (View::Picker, 1));
        assert!(b.engine.map().is_some());
    }

    #[test]
    fn a_saved_scan_keeps_to_itself() {
        let mut engine = Engine::new(Arc::new(|| {}));
        engine.open_saved(heft_scan::Saved {
            root: "/home/sam".into(),
            scanned_at: 0,
            tree: heft_fixture::home(1, 0.2),
            disks: Vec::new(),
        });
        let mut b = Bench {
            engine,
            picture: Picture::default(),
            now: 0.0,
        };
        b.wait(|e| e.map().is_some());
        assert_eq!(b.engine.places[0].name, "Home");
        b.engine.rescan("/home/sam/Music".into());
        assert!(!b.engine.busy());
        b.engine.go_to_path(Path::new("/tmp"));
        assert_eq!(b.engine.events[0], Event::NotInScan("tmp".into()));
    }

    /// Run by hand, in release: how long a frame of a big map takes.
    #[test]
    #[ignore]
    fn frame_time() {
        let map = Map::from_scan(heft_fixture::home(1, 40.0), Settings::default());
        println!("{} entries", map.entries.len());
        for i in [0, 1, 5, 40, 900, 20_000] {
            let mut p = Picture::default();
            let camera = map.anchor(i);
            let start = Instant::now();
            for _ in 0..50 {
                p.mesh.clear();
                p.labels.clear();
                let (mesh, labels) = (&mut p.mesh, &mut p.labels);
                scene::draw(&map, camera, SCREEN, &PALETTE, 1.0, mesh, labels);
            }
            let time = start.elapsed() / 50;
            let (t, l) = (p.mesh.indices.len() / 3, p.mesh.lines.len());
            println!(
                "{time:?}: {t} triangles, {l} lines, {} labels",
                p.labels.len()
            );
        }
    }
}
