//! What of the map is visible from the camera: each cell near enough to
//! see, as triangles with its color, the gap lines between cells, and the
//! labels that fit. Whole subtrees are skipped once they're too far away,
//! too thin, or out of angle. The rules are those of heft on Linux, but for
//! the labels: here they stay inside their cells.

use std::f64::consts::TAU;

use heft_geom::hyper::{Camera, scale_at, unproject, visible_spread, wedge_distance};
use heft_geom::{Disk, Entry, Map, ORIGIN, Polar};
use heft_scan::Kind;

use crate::mesh::{Color, Grid, Lens, Mesh, Screen};

/// Every color the map uses. The app picks them; see Palette.swift.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Palette {
    pub disk: Color,
    pub rim: Color,
    pub gap: Color,
    pub root: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_on_dark: Color,
    pub text_on_light: Color,
    /// Used and free space in the picker's rings, where no breakdown is known.
    pub used: Color,
    pub free: Color,
    pub categories: [Color; 9],
    /// How far folders are mixed toward the disk's color.
    pub folder_tint: f32,
}

impl Palette {
    fn text_on(&self, fill: Color) -> Color {
        if fill.contrast(self.text_on_light) > fill.contrast(self.text_on_dark) {
            self.text_on_light
        } else {
            self.text_on_dark
        }
    }

    /// Folders are tinted by what they mostly hold: strongly if it's nearly
    /// all one kind, faintly if it's a mix (in five steps).
    fn cell(&self, map: &Map, i: usize) -> Color {
        let e = &map.entries[i];
        if i == 0 {
            return self.root;
        }
        if e.mount_point {
            return self.rim;
        }
        let (category, share) = map.dominant(i);
        let color = self.categories[category as usize];
        if e.kind != Kind::Dir {
            return color;
        }
        let mixed = ((1.0 - share) * 4.0).round() / 4.0;
        color.mix(self.disk, self.folder_tint + 0.5 * mixed as f32)
    }
}

pub struct Label {
    pub node: usize,
    pub pos: [f32; 2],
    pub size: f32,
    pub color: Color,
    /// Room along the text, which is level however its cell lies.
    pub room: f32,
    /// Room for the size below the name.
    pub two_lines: bool,
}

/// Cells narrower than this many pixels aren't drawn; at the rim they'd
/// only be texture.
const MIN_CELL: f64 = 3.0;

pub fn draw(
    map: &Map,
    camera: Polar,
    screen: Screen,
    palette: &Palette,
    alpha: f32,
    mesh: &mut Mesh,
    labels: &mut Vec<Label>,
) {
    let r = (screen.r * screen.scale) as f64;
    // Beyond this distance a cell is under MIN_CELL: the disk's scale falls
    // off as about 2R·e^−d per unit, and cells are about cell_width across.
    let cutoff = (2.0 * r * map.settings.cell_width / MIN_CELL).ln();
    // Nothing inside a wedge of angle Δθ ever looks wider than about
    // R·Δθ·e^ρc. Children come largest first, so the first too thin ends
    // its folder.
    let thinnest = MIN_CELL / (r * camera.rho.exp());
    let lens = Lens::new(camera, screen);
    let flat = Camera::new(camera);
    let gap = palette.gap.fade(alpha);
    let mut grid = Grid::default();
    // Cells to look at, and whether the parent drew the line they start at.
    let mut stack = vec![(0usize, false)];
    while let Some((i, joined)) = stack.pop() {
        let e = &map.entries[i];
        if i != 0 && wedge_distance(camera, e.t0, e.t1, e.r0, f64::INFINITY) > cutoff {
            continue;
        }
        let mut lined = false;
        if i == 0 || 2.0 * r * seen_width(e, camera) >= MIN_CELL {
            lens.cell(e.t0, e.t1, e.r0, e.r1, &mut grid);
            let (w, h) = grid.extent();
            if w * screen.scale >= 0.8 || h * screen.scale >= 0.8 {
                let color = palette.cell(map, i);
                grid.fill(mesh, color.fade(alpha));
                lined = w * screen.scale > 4.0 && h * screen.scale > 4.0;
                if lined {
                    mesh.polyline(grid.outer(), gap, 1.0);
                    if i != 0 {
                        for side in grid.sides() {
                            mesh.polyline(side, gap, 1.0);
                        }
                        if !joined {
                            mesh.polyline(grid.inner(), gap, 1.0);
                        }
                    }
                }
                let text = palette.text_on(color).fade(alpha);
                labels.extend(label(map, i, camera, &flat, screen, text, (w, h)));
            }
        }
        // All children start at r1; if that's out of reach, so are they.
        if e.r1 - camera.rho > cutoff {
            continue;
        }
        let kids = map.children(i);
        let entries = &map.entries[kids.clone()];
        if entries.len() <= 32 {
            let wide = entries.iter().take_while(|k| k.t1 - k.t0 >= thinnest);
            stack.extend((kids.start..).zip(wide).map(|(k, _)| (k, lined)));
        } else if let Some(spread) = visible_spread(camera, e.r1, cutoff) {
            // A big folder: only the children within reach in angle can be seen.
            let base = e.t0 + (camera.theta - e.t0).rem_euclid(TAU);
            for shift in [-TAU, 0.0, TAU] {
                let lo = e.t0.max(base + shift - spread);
                let hi = e.t1.min(base + shift + spread);
                if lo >= hi {
                    continue;
                }
                let first = entries.partition_point(|k| k.t1 <= lo);
                let near = entries[first..]
                    .iter()
                    .take_while(|k| k.t0 < hi && k.t1 - k.t0 >= thinnest);
                stack.extend((kids.start + first..).zip(near).map(|(k, _)| (k, lined)));
            }
        }
    }
}

/// How wide a cell looks: its width at the radius nearest the camera, seen
/// from that distance, or its outer edge, seen from its own, whichever is
/// more. Pairing the outer width with the nearest distance would count a
/// folder of thousands of hair-thin spikes as thousands of cells.
fn seen_width(e: &Entry, camera: Polar) -> f64 {
    let angle = e.t1 - e.t0;
    let own = wedge_distance(camera, e.t0, e.t1, e.r0, e.r1);
    let outer = wedge_distance(camera, e.t0, e.t1, e.r1, e.r1);
    let near = camera.rho.clamp(e.r0, e.r1);
    (angle * near.sinh() * (-own).exp()).max(angle * e.r1.sinh() * (-outer).exp())
}

/// One cell's outline, drawn over everything else.
pub fn outline(
    map: &Map,
    i: usize,
    camera: Polar,
    screen: Screen,
    color: Color,
    width: f32,
    mesh: &mut Mesh,
) {
    let e = &map.entries[i];
    let mut grid = Grid::default();
    Lens::new(camera, screen).cell(e.t0, e.t1, e.r0, e.r1, &mut grid);
    mesh.polyline(grid.outer(), color, width);
    if i != 0 {
        mesh.polyline(grid.inner(), color, width);
        for side in grid.sides() {
            mesh.polyline(side, color, width);
        }
    }
}

/// Where a cell's label goes and whether there's room: at the point of the
/// cell nearest the camera, kept a little inside its edges, so a ring
/// wrapped around the view gets its name where you're looking.
fn label(
    map: &Map,
    i: usize,
    camera: Polar,
    flat: &Camera,
    screen: Screen,
    color: Color,
    (w, h): (f32, f32),
) -> Option<Label> {
    if w < 30.0 || h < 12.0 {
        return None;
    }
    let e = &map.entries[i];
    let at = label_point(e, i == 0, camera);
    let z = flat.project(at.rho, at.theta);
    let unit = (scale_at(z) * screen.r as f64) as f32;
    let (across, deep) = if i == 0 {
        (2.0 * e.r1 as f32 * unit, 2.0 * e.r1 as f32 * unit)
    } else {
        (
            ((e.t1 - e.t0) * at.rho.sinh()) as f32 * unit,
            (e.r1 - e.r0).min(1.4) as f32 * unit,
        )
    };
    // Bigger text nearer the middle.
    let size = (11.0 + 5.0 * (1.0 - z.norm2() as f32).min(1.0)).round();
    if deep < size * 1.3 || across < 30.0 {
        return None;
    }
    let pos = [
        screen.cx + z.x as f32 * screen.r,
        screen.cy + z.y as f32 * screen.r,
    ];
    let around = |half_height| level_room(e, i == 0, camera, screen, pos, half_height);
    let (left, right) = around(size * 0.5);
    // Names slide along to where they fit, but no further. This is about
    // half of what a name takes up; the app measures it exactly.
    let wanted = e.name.chars().count() as f32 * size * 0.3 + 4.0;
    let half = wanted.min((left + right) / 2.0);
    let shift = (half - left).max(0.0) - (half - right).max(0.0);
    let room = 2.0 * (left + shift).min(right - shift);
    if room < 24.0 {
        return None;
    }
    let (left, right) = around(size * 1.15);
    let below = 2.0 * (left + shift).min(right - shift);
    Some(Label {
        node: i,
        pos: [pos[0] + shift, pos[1]],
        size,
        color,
        room,
        two_lines: deep > 2.8 * size && below >= 0.75 * room.min(60.0),
    })
}

/// How far a level strip around a point, this far up and down from it, can
/// reach to the left and to the right before it leaves the cell.
fn level_room(
    e: &Entry,
    root: bool,
    camera: Polar,
    screen: Screen,
    [x, y]: [f32; 2],
    half_height: f32,
) -> (f32, f32) {
    const STEP: f32 = 8.0;
    const MOST: f32 = 130.0;
    let inside = |x: f32, y: f32| {
        let z = Disk::new(
            ((x - screen.cx) / screen.r) as f64,
            ((y - screen.cy) / screen.r) as f64,
        );
        if z.norm2() >= 1.0 {
            return false;
        }
        let p = unproject(z, camera);
        p.rho <= e.r1 && (root || p.rho >= e.r0 && (p.theta - e.t0).rem_euclid(TAU) <= e.t1 - e.t0)
    };
    let reach = |side: f32| {
        let fits = |d: f32| {
            let x = x + side * d;
            inside(x, y - half_height) && inside(x, y + half_height)
        };
        if !fits(0.0) {
            return 0.0;
        }
        let mut d = 0.0;
        while d < MOST && fits(d + STEP) {
            d += STEP;
        }
        // Down to a pixel, or names would jump between lengths as the map
        // moves.
        let mut step = STEP / 2.0;
        while step >= 0.5 {
            if fits(d + step) {
                d += step;
            }
            step /= 2.0;
        }
        (d - 3.0).max(0.0)
    };
    (reach(-1.0), reach(1.0))
}

fn label_point(e: &Entry, root: bool, camera: Polar) -> Polar {
    if root {
        return ORIGIN;
    }
    let width = e.t1 - e.t0;
    let margin = (width / 2.0).min(0.15 * width + 0.6 / (e.r1 - 0.4).max(0.1).sinh());
    let into = (camera.theta - e.t0).rem_euclid(TAU);
    let theta = if into <= width {
        e.t0 + into.clamp(margin, (width - margin).max(margin))
    } else if into - width < TAU - into {
        e.t1 - margin
    } else {
        e.t0 + margin
    };
    let depth = e.r1 - e.r0;
    let rho = camera.rho.clamp(e.r0 + 0.35 * depth, e.r1 - 0.35 * depth);
    Polar { rho, theta }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use heft_geom::Settings;

    pub const PALETTE: Palette = Palette {
        disk: Color(0xffee_f2f4),
        rim: Color(0xffbd_c9cf),
        gap: Color(0xffee_f2f4),
        root: Color(0xfff7_fafb),
        text: Color(0xff24_1d1d),
        text_muted: Color(0xff75_6b6b),
        text_on_dark: Color(0xffff_ffff),
        text_on_light: Color(0xff24_1d1d),
        used: Color(0xff8a_959b),
        free: Color(0xffd2_dde2),
        categories: [Color(0xff35_119d); 9],
        folder_tint: 0.2,
    };

    pub const SCREEN: Screen = Screen {
        cx: 450.0,
        cy: 400.0,
        r: 380.0,
        scale: 2.0,
    };

    #[test]
    fn draws_the_fixture_inside_the_disk() {
        let map = Map::from_scan(heft_fixture::home(1, 1.0), Settings::default());
        for i in [0, 1, 5, 40, 900] {
            let (mut mesh, mut labels) = (Mesh::default(), Vec::new());
            let camera = map.anchor(i);
            draw(&map, camera, SCREEN, &PALETTE, 1.0, &mut mesh, &mut labels);
            assert!(!mesh.indices.is_empty() && !labels.is_empty());
            for v in &mesh.vertices {
                assert!((v.x - SCREEN.cx).hypot(v.y - SCREEN.cy) <= SCREEN.r + 0.01);
            }
            assert!(labels.iter().any(|l| l.node == i), "no label on {i}");
        }
    }

    #[test]
    fn labels_stay_in_their_cells() {
        let map = Map::from_scan(heft_fixture::home(1, 1.0), Settings::default());
        let mut seen = 0;
        for i in [0, 1, 3, 5, 40, 200, 900] {
            let (mut mesh, mut labels) = (Mesh::default(), Vec::new());
            let camera = map.anchor(i);
            draw(&map, camera, SCREEN, &PALETTE, 1.0, &mut mesh, &mut labels);
            for l in &labels {
                for (sx, sy) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
                    let x = l.pos[0] + sx * l.room - SCREEN.cx;
                    let y = l.pos[1] + sy * l.size - SCREEN.cy;
                    let z = Disk::new((x / SCREEN.r) as f64, (y / SCREEN.r) as f64);
                    assert_eq!(map.locate(unproject(z, camera)), l.node);
                    seen += 1;
                }
            }
        }
        assert!(seen > 200, "{seen}");
    }

    #[test]
    fn text_is_readable_on_any_fill() {
        for v in 0..=255u32 {
            for fill in [v | v << 8 | v << 16, v, v << 8, v << 16] {
                let fill = Color(0xff00_0000 | fill);
                let text = PALETTE.text_on(fill);
                assert!(text.contrast(fill) >= 4.0, "{fill:?}");
            }
        }
    }
}
