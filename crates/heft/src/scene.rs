//! Works out what of the map is visible from the camera: each cell near
//! enough to see, as an outline on screen with its color, and the labels
//! that fit. Whole subtrees are skipped once they're too far away, too
//! thin, or out of angle.

use std::f64::consts::TAU;

use eframe::egui::Color32;
use heft_geom::hyper::{Camera, Disk, visible_spread, wedge_distance};
use heft_geom::{Map, Polar, label};
use heft_scan::Kind;

use crate::theme::{Theme, mix};

pub struct Cell {
    pub node: usize,
    pub outline: Vec<[f32; 2]>,
    pub fill: Color32,
    /// Big enough on screen for a gap line around it.
    pub gap: bool,
}

pub struct Label {
    pub node: usize,
    pub pos: [f32; 2],
    pub size: f32,
    pub color: Color32,
    /// How wide the text can be, in points like its size.
    pub room: f32,
    pub two_lines: bool,
}

/// The screen: where the disk's center is and its radius, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
    pub pixels_per_point: f32,
}

impl Screen {
    pub fn point(&self, z: Disk) -> [f32; 2] {
        [self.cx + z.x as f32 * self.r, self.cy + z.y as f32 * self.r]
    }

    pub fn disk(&self, x: f32, y: f32) -> Disk {
        Disk::new(
            ((x - self.cx) / self.r) as f64,
            ((y - self.cy) / self.r) as f64,
        )
    }
}

/// Cells narrower than this on screen (pixels) aren't drawn; at the rim they'd only be texture.
const MIN_CELL_PX: f64 = 3.0;

pub fn visible(
    map: &Map,
    camera: Polar,
    screen: Screen,
    theme: &Theme,
    root_color: Color32,
) -> (Vec<Cell>, Vec<Label>) {
    let r = screen.r as f64;
    // Beyond this distance a cell is under MIN_CELL_PX: the disk's scale
    // falls off as about 2R·e^−d per unit, and cells are about cell_width
    // across. The number of cells within reach grows as e^d, so this
    // cutoff decides most of the frame's cost.
    let cutoff = (2.0 * r * map.settings.cell_width / MIN_CELL_PX).ln();
    let cam = Camera::new(camera);
    let to_screen = |z: Disk| screen.point(z);
    let mut cells = Vec::new();
    let mut labels = Vec::new();
    let mut stack = vec![0usize];
    while let Some(i) = stack.pop() {
        let e = &map.entries[i];
        if i != 0 {
            if wedge_distance(camera, e.t0, e.t1, e.r0, f64::INFINITY) > cutoff {
                continue;
            }
            // How wide the cell looks: its width at the radius nearest the
            // camera, seen from that distance, or its (widest) outer edge,
            // seen from its own distance, whichever is more. Pairing the
            // outer width with the nearest distance would count a folder of
            // thousands of hair-thin spikes as thousands of cells.
            let own = wedge_distance(camera, e.t0, e.t1, e.r0, e.r1);
            let angle = e.t1 - e.t0;
            let near = camera.rho.clamp(e.r0, e.r1);
            let outer = wedge_distance(camera, e.t0, e.t1, e.r1, e.r1);
            let width =
                (angle * near.sinh() * (-own).exp()).max(angle * e.r1.sinh() * (-outer).exp());
            if 2.0 * r * width >= MIN_CELL_PX {
                let mut outline = Vec::new();
                cam.arc(e.r1, e.t0, e.t1, to_screen, &mut outline);
                cam.radial(e.t1, e.r1, e.r0, to_screen, &mut outline);
                cam.arc(e.r0, e.t1, e.t0, to_screen, &mut outline);
                cam.radial(e.t0, e.r0, e.r1, to_screen, &mut outline);
                let fill = color(map, i, theme);
                add_cell(
                    &mut cells,
                    &mut labels,
                    map,
                    i,
                    outline,
                    fill,
                    camera,
                    screen,
                    theme,
                );
            }
        } else {
            let mut outline = Vec::new();
            cam.arc(e.r1, e.t0, e.t1, to_screen, &mut outline);
            add_cell(
                &mut cells,
                &mut labels,
                map,
                0,
                outline,
                root_color,
                camera,
                screen,
                theme,
            );
        }
        // All kids start at r1; if that's out of reach, so are they.
        if e.r1 - camera.rho > cutoff {
            continue;
        }
        let kids = map.children(i);
        // Nothing inside a wedge of angle Δθ ever looks wider than about
        // R·Δθ·e^ρc on screen. Kids come largest first, so their angles
        // shrink: stop at the first too thin.
        let thinnest = MIN_CELL_PX / (r * camera.rho.exp());
        let entries = &map.entries[kids.clone()];
        if entries.len() <= 32 {
            for (k, kid) in entries.iter().enumerate() {
                if kid.t1 - kid.t0 < thinnest {
                    break;
                }
                stack.push(kids.start + k);
            }
        } else if let Some(spread) = visible_spread(camera, e.r1, cutoff) {
            // A big folder: only the kids within reach in angle can be seen.
            let base = e.t0 + (camera.theta - e.t0).rem_euclid(TAU);
            for shift in [-TAU, 0.0, TAU] {
                let lo = e.t0.max(base + shift - spread);
                let hi = e.t1.min(base + shift + spread);
                if lo >= hi {
                    continue;
                }
                let first = entries.partition_point(|k| k.t1 <= lo);
                for (k, kid) in entries.iter().enumerate().skip(first) {
                    if kid.t0 >= hi || kid.t1 - kid.t0 < thinnest {
                        break;
                    }
                    stack.push(kids.start + k);
                }
            }
        }
    }
    (cells, labels)
}

#[allow(clippy::too_many_arguments)]
fn add_cell(
    cells: &mut Vec<Cell>,
    labels: &mut Vec<Label>,
    map: &Map,
    i: usize,
    outline: Vec<[f32; 2]>,
    fill: Color32,
    camera: Polar,
    screen: Screen,
    theme: &Theme,
) {
    let (mut minx, mut miny, mut maxx, mut maxy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in &outline {
        minx = minx.min(p[0]);
        maxx = maxx.max(p[0]);
        miny = miny.min(p[1]);
        maxy = maxy.max(p[1]);
    }
    let (w, h) = (maxx - minx, maxy - miny);
    if w < 0.8 && h < 0.8 {
        return;
    }
    let ppp = screen.pixels_per_point;
    if w >= 30.0 * ppp
        && h >= 12.0 * ppp
        && let Some(l) = label::Label::new(map, i, &Camera::new(camera), screen.r / ppp)
    {
        labels.push(Label {
            node: i,
            pos: [screen.cx + l.at[0] * ppp, screen.cy + l.at[1] * ppp],
            size: l.size,
            color: theme.text_on(fill),
            room: l.room,
            two_lines: l.two_lines,
        });
    }
    cells.push(Cell {
        node: i,
        outline,
        fill,
        gap: w > 4.0 && h > 4.0,
    });
}

/// Folders are tinted by what they mostly hold: strongly if it's nearly all
/// one kind, faintly if it's a mix (in five steps).
fn color(map: &Map, i: usize, theme: &Theme) -> Color32 {
    let e = &map.entries[i];
    if e.mount_point {
        return theme.rim;
    }
    let (category, share) = map.dominant(i);
    let c = theme.category(category);
    if e.kind != Kind::Dir {
        return c;
    }
    let mixed = ((1.0 - share) * 4.0).round() / 4.0;
    mix(c, theme.disk, theme.folder_tint + 0.5 * mixed as f32)
}
