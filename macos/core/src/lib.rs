//! The part of heft's Mac app that isn't AppKit, behind the C interface in
//! Sources/HeftCore/heft_core.h. It builds and its tests run on Linux too.
//!
//! An engine belongs to the thread that made it. Text goes both ways as
//! UTF-8 with a length; what the engine hands out stays valid until the
//! next call into it, so Swift copies it right away.

#![allow(clippy::missing_safety_doc)]

mod bundles;
mod engine;
mod mesh;
mod picker;
mod scene;

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use heft_geom::Category;
use heft_scan::Kind;

use engine::{Engine, Event, Picture, View};
use mesh::{Color, Line, Screen, Vertex};
use picker::State;
use scene::Palette;

pub struct Heft {
    engine: Engine,
    picture: Picture,
    labels: Vec<HeftLabel>,
    captions: Vec<HeftCaption>,
    /// Holds text handed out until the next call.
    text: String,
    nodes: Vec<u32>,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct HeftText {
    bytes: *const u8,
    length: usize,
}

impl HeftText {
    fn new(text: &str) -> HeftText {
        HeftText {
            bytes: text.as_ptr(),
            length: text.len(),
        }
    }

    unsafe fn string(self) -> String {
        if self.length == 0 {
            return String::new();
        }
        let bytes = unsafe { std::slice::from_raw_parts(self.bytes, self.length) };
        String::from_utf8_lossy(bytes).into_owned()
    }

    unsafe fn path(self) -> PathBuf {
        PathBuf::from(unsafe { self.string() })
    }
}

#[repr(C)]
pub struct HeftDisk {
    name: HeftText,
    path: HeftText,
    total: u64,
    used: u64,
}

#[repr(C)]
pub struct HeftLabel {
    name: HeftText,
    bytes: u64,
    x: f32,
    y: f32,
    size: f32,
    room: f32,
    color: Color,
    two_lines: bool,
}

#[repr(C)]
pub struct HeftCaption {
    place: u32,
    x: f32,
    y: f32,
    disc: f32,
}

#[repr(C)]
pub struct HeftFrame {
    vertices: *const Vertex,
    vertex_count: usize,
    indices: *const u32,
    index_count: usize,
    lines: *const Line,
    line_count: usize,
    labels: *const HeftLabel,
    label_count: usize,
    captions: *const HeftCaption,
    caption_count: usize,
    hub_x: f32,
    hub_y: f32,
    hub_scale: f32,
    map_alpha: f32,
    moving: bool,
}

#[repr(C)]
pub struct HeftStatus {
    generation: u32,
    current: u32,
    here: u32,
    place_count: u32,
    /// The cell or place under the pointer, or the place in the middle of
    /// the picker, or −1.
    hovered: i64,
    focus: i64,
    in_picker: bool,
    has_map: bool,
    scanning: bool,
    busy: bool,
    saved: bool,
    can_go_back: bool,
    can_go_forward: bool,
}

#[repr(C)]
pub struct HeftItem {
    name: HeftText,
    parent_name: HeftText,
    size: u64,
    /// 0 for the root.
    parent_size: u64,
    files: u64,
    modified: i64,
    categories: [u64; 9],
    category: u32,
    category_share: f64,
    is_folder: bool,
    is_root: bool,
    unreadable: bool,
    mount_point: bool,
}

#[repr(C)]
pub struct HeftPlace {
    name: HeftText,
    path: HeftText,
    problem: HeftText,
    has_space: bool,
    total: u64,
    /// Bytes used, or 0 while unknown.
    used: u64,
    categories: [u64; 9],
    scanned: bool,
    scanning: bool,
}

#[repr(C)]
pub struct HeftEvent {
    /// 0 nothing, 1 rescanned, 2 a rescan failed, 3 not in the last scan.
    kind: u32,
    name: HeftText,
    detail: HeftText,
    change: i64,
}

struct Context(*mut c_void);
// Swift's callback only hops to the main thread with it.
unsafe impl Send for Context {}
unsafe impl Sync for Context {}

/// `wake` is called from other threads when there's something new to draw.
#[unsafe(no_mangle)]
pub extern "C" fn heft_new(wake: extern "C" fn(*mut c_void), context: *mut c_void) -> *mut Heft {
    let context = Context(context);
    let wake = Arc::new(move || {
        let context = &context;
        wake(context.0)
    });
    Box::into_raw(Box::new(Heft {
        engine: Engine::new(wake),
        picture: Picture::default(),
        labels: Vec::new(),
        captions: Vec::new(),
        text: String::new(),
        nodes: Vec::new(),
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_add_folder(h: &mut Heft, name: HeftText, path: HeftText) {
    let (name, path) = unsafe { (name.string(), path.path()) };
    h.engine.add_folder(name, path);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn heft_set_disks(h: &mut Heft, disks: *const HeftDisk, count: usize) {
    let disks = if count == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(disks, count) }
    };
    let disks = disks
        .iter()
        .map(|d| unsafe { (d.name.string(), d.path.path(), d.total, d.used) });
    h.engine.set_disks(disks.collect());
}

/// Goes to a file or folder, scanning the place it's in first if needed.
#[unsafe(no_mangle)]
pub extern "C" fn heft_go_to_path(h: &mut Heft, path: HeftText) {
    h.engine.go_to_path(&unsafe { path.path() });
}

/// Shows a saved scan; returns what's wrong with the file, or nothing.
#[unsafe(no_mangle)]
pub extern "C" fn heft_open_saved(h: &mut Heft, file: HeftText) -> HeftText {
    let file = std::fs::File::open(unsafe { file.path() });
    h.text = match file.and_then(heft_scan::read_json) {
        Ok(saved) => {
            h.engine.open_saved(saved);
            String::new()
        }
        Err(e) => e.to_string(),
    };
    HeftText::new(&h.text)
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_close_saved(h: &mut Heft) {
    h.engine.close_saved();
}

/// Saves the scan on screen as heft-scan would, with `now` in Unix seconds;
/// returns what went wrong, or nothing.
#[unsafe(no_mangle)]
pub extern "C" fn heft_save(h: &mut Heft, file: HeftText, now: i64) -> HeftText {
    h.text = match save(&h.engine, &unsafe { file.path() }, now) {
        Ok(()) => String::new(),
        Err(e) => e.to_string(),
    };
    HeftText::new(&h.text)
}

fn save(engine: &Engine, file: &Path, now: i64) -> std::io::Result<()> {
    let Some(map) = engine.map() else {
        return Ok(());
    };
    let disks: Vec<heft_scan::Disk> = engine
        .places
        .iter()
        .filter_map(|p| {
            let (total, used) = p.space?;
            Some(heft_scan::Disk {
                name: p.name.clone(),
                mount: p.path.clone(),
                device: String::new(),
                fs: String::new(),
                total,
                used,
            })
        })
        .collect();
    let mut out = std::io::BufWriter::new(std::fs::File::create(file)?);
    let root = &engine.places[engine.here].path;
    heft_scan::write_json(&mut out, root, now, &map.subtree(0), &disks)?;
    std::io::Write::flush(&mut out)
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_set_still(h: &mut Heft, still: bool) {
    h.engine.still = still;
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_set_open_bundles(h: &mut Heft, open: bool) {
    h.engine.open_bundles = open;
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_start_over(h: &mut Heft) {
    h.engine.start_over();
}

/// Draws the frame for a time in seconds. The palette and screen are in
/// points; the result stays valid until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn heft_frame(
    h: &mut Heft,
    now: f64,
    screen: Screen,
    palette: &Palette,
) -> HeftFrame {
    h.engine.frame(now, screen, palette, &mut h.picture);
    let p = &h.picture;
    h.labels.clear();
    if let Some(map) = h.engine.map() {
        let place = &h.engine.places[h.engine.here].name;
        h.labels.extend(p.labels.iter().map(|l| HeftLabel {
            name: HeftText::new(if l.node == 0 {
                place
            } else {
                &map.entries[l.node].name
            }),
            bytes: map.entries[l.node].size,
            x: l.pos[0],
            y: l.pos[1],
            size: l.size,
            room: l.room,
            color: l.color,
            two_lines: l.two_lines,
        }));
    }
    h.captions.clear();
    h.captions.extend(p.captions.iter().map(|c| HeftCaption {
        place: c.place as u32,
        x: c.pos[0],
        y: c.pos[1],
        disc: c.disc,
    }));
    HeftFrame {
        vertices: p.mesh.vertices.as_ptr(),
        vertex_count: p.mesh.vertices.len(),
        indices: p.mesh.indices.as_ptr(),
        index_count: p.mesh.indices.len(),
        lines: p.mesh.lines.as_ptr(),
        line_count: p.mesh.lines.len(),
        labels: h.labels.as_ptr(),
        label_count: h.labels.len(),
        captions: h.captions.as_ptr(),
        caption_count: h.captions.len(),
        hub_x: p.hub.0[0],
        hub_y: p.hub.0[1],
        hub_scale: p.hub.1,
        map_alpha: p.map_alpha,
        moving: p.moving,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_status(h: &Heft) -> HeftStatus {
    let e = &h.engine;
    let index = |i: Option<usize>| i.map_or(-1, |i| i as i64);
    let in_picker = e.view == View::Picker;
    HeftStatus {
        generation: e.generation,
        current: e.current as u32,
        here: e.here as u32,
        place_count: e.places.len() as u32,
        hovered: index(e.hovered),
        focus: index(e.focus().filter(|_| in_picker)),
        in_picker,
        has_map: e.map().is_some(),
        scanning: e.scanning(),
        busy: e.busy(),
        saved: e.saved,
        can_go_back: e.can_go_back(),
        can_go_forward: e.can_go_forward(),
    }
}

/// An entry of the map on screen; false if there's no such entry.
#[unsafe(no_mangle)]
pub extern "C" fn heft_item(h: &Heft, node: u32, out: &mut HeftItem) -> bool {
    let e = &h.engine;
    let Some(map) = e.map().filter(|m| (node as usize) < m.entries.len()) else {
        return false;
    };
    let i = node as usize;
    let name = |i: usize| match i {
        0 => HeftText::new(&e.places[e.here].name),
        _ => HeftText::new(&map.entries[i].name),
    };
    let entry = &map.entries[i];
    let parent = map.parent(i);
    let breakdown = map.breakdown(i);
    let (category, share) = breakdown.dominant();
    *out = HeftItem {
        name: name(i),
        parent_name: parent.map_or(HeftText::new(""), name),
        size: entry.size,
        parent_size: parent.map_or(0, |p| map.entries[p].size),
        files: entry.files,
        modified: entry.mtime,
        categories: Category::ALL.map(|c| breakdown.get(c)),
        category: category as u32,
        category_share: share,
        is_folder: entry.kind == Kind::Dir,
        is_root: i == 0,
        unreadable: entry.unreadable,
        mount_point: entry.mount_point,
    };
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_place(h: &Heft, index: u32, out: &mut HeftPlace) -> bool {
    let Some(p) = h.engine.places.get(index as usize) else {
        return false;
    };
    let breakdown = p.map.as_ref().map(|m| m.breakdown(0)).unwrap_or_default();
    // Mount points and Home are always valid UTF-8 on a Mac.
    let path = p.path.to_str().unwrap_or("/");
    *out = HeftPlace {
        name: HeftText::new(&p.name),
        path: HeftText::new(path),
        problem: HeftText::new(match &p.state {
            State::Failed(e) => e,
            _ => "",
        }),
        has_space: p.space.is_some(),
        total: p.space.map_or(0, |s| s.0),
        used: p.used().unwrap_or(0),
        categories: Category::ALL.map(|c| breakdown.get(c)),
        scanned: p.map.is_some(),
        scanning: p.state == State::Scanning,
    };
    true
}

/// Where an entry of the map on screen is on disk.
#[unsafe(no_mangle)]
pub extern "C" fn heft_path(h: &mut Heft, node: u32) -> HeftText {
    let known = h.engine.map().map_or(1, |m| m.entries.len());
    let node = (node as usize).min(known - 1);
    h.text = h.engine.path(node).to_string_lossy().into_owned();
    HeftText::new(&h.text)
}

/// The entries from the root down to the one under the crosshair.
#[unsafe(no_mangle)]
pub extern "C" fn heft_trail(h: &mut Heft, count: &mut usize) -> *const u32 {
    let trail = h.engine.map().map(|m| m.path(h.engine.current));
    h.nodes = trail
        .unwrap_or_default()
        .iter()
        .map(|&n| n as u32)
        .collect();
    *count = h.nodes.len();
    h.nodes.as_ptr()
}

/// Takes the oldest thing there is to say.
#[unsafe(no_mangle)]
pub extern "C" fn heft_next_event(h: &mut Heft) -> HeftEvent {
    let (kind, name, detail, change) = match h.engine.events.pop_front() {
        None => (0, String::new(), String::new(), 0),
        Some(Event::Rescanned(name, change)) => (1, name, String::new(), change),
        Some(Event::RescanFailed(name, why)) => (2, name, why, 0),
        Some(Event::NotInScan(name)) => (3, name, String::new(), 0),
    };
    h.text = name + &detail;
    let (name, detail) = h.text.split_at(h.text.len() - detail.len());
    HeftEvent {
        kind,
        name: HeftText::new(name),
        detail: HeftText::new(detail),
        change,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_hit(h: &Heft, x: f32, y: f32) -> i64 {
    h.engine.hit(x, y).map_or(-1, |i| i as i64)
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_hover(h: &mut Heft, x: f32, y: f32) {
    h.engine.hover(Some((x, y)));
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_hover_end(h: &mut Heft) {
    h.engine.hover(None);
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_click(h: &mut Heft, x: f32, y: f32) {
    h.engine.click(x, y);
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_drag_begin(h: &mut Heft, x: f32, y: f32) {
    h.engine.drag_begin(x, y);
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_drag_to(h: &mut Heft, x: f32, y: f32) {
    h.engine.drag_to(x, y);
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_drag_end(h: &mut Heft, vx: f32, vy: f32) {
    h.engine.drag_end(vx, vy);
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_pan(h: &mut Heft, dx: f32, dy: f32) {
    h.engine.pan(dx, dy);
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_halt(h: &mut Heft) {
    h.engine.halt();
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_pinch_begin(h: &mut Heft) {
    h.engine.pinch_begin();
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_pinch_by(h: &mut Heft, amount: f64, x: f32, y: f32) {
    h.engine.pinch_by(amount, x, y);
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_pinch_end(h: &mut Heft) {
    h.engine.pinch_end();
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_go_to(h: &mut Heft, node: u32) {
    h.engine.go_to(node as usize);
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_enter(h: &mut Heft, place: u32) {
    h.engine.enter(place as usize);
}

/// The moves that need nothing but a name.
#[repr(C)]
pub enum HeftMove {
    Back,
    Forward,
    Out,
    In,
    Left,
    Right,
    Top,
    Picker,
    LeavePicker,
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_move(h: &mut Heft, how: HeftMove) {
    let e = &mut h.engine;
    match how {
        HeftMove::Back => e.go_back(),
        HeftMove::Forward => e.go_forward(),
        HeftMove::Out => e.step_out(),
        HeftMove::In => e.step_in(),
        HeftMove::Left => e.turn(-1),
        HeftMove::Right => e.turn(1),
        HeftMove::Top => e.go_to_top(),
        HeftMove::Picker => e.open_picker(),
        HeftMove::LeavePicker => e.leave_picker(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn heft_rescan(h: &mut Heft, path: HeftText) {
    h.engine.rescan(unsafe { path.path() });
}

/// Something went to the Trash.
#[unsafe(no_mangle)]
pub extern "C" fn heft_removed(h: &mut Heft, path: HeftText) {
    h.engine.remove(unsafe { path.path() });
}

/// Something came back out of it, to where it was.
#[unsafe(no_mangle)]
pub extern "C" fn heft_restored(h: &mut Heft, path: HeftText) {
    h.engine.restore(unsafe { path.path() });
}
