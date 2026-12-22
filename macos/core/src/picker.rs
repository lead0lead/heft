//! The disk picker: a small hyperbolic world of its own, with the Mac in
//! the middle and Home and each disk as a disc around it. A disc has
//! exactly the map's root radius, so when one sits in the middle of the
//! view it looks just like the root of that place's map, and going from one
//! to the other is a fade, not a jump.

use std::f64::consts::{PI, TAU};
use std::path::PathBuf;
use std::sync::Arc;

use heft_geom::hyper::{Disk, distance, project, scale_at, translate, unproject};
use heft_geom::{Category, Map, ORIGIN, Polar, Settings};

use crate::mesh::{Color, Mesh, Screen};
use crate::scene::Palette;

/// How far the usage ring reaches beyond the disc (hyperbolic units).
const RING: f64 = 0.4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Scanning,
    Failed(String),
}

pub struct Place {
    /// Stays the same while disks come and go around it.
    pub id: u32,
    pub name: String,
    /// The folder to scan for it: a mount point, or a folder like Home.
    pub path: PathBuf,
    /// For disks: capacity and how much of it is used, in bytes.
    pub space: Option<(u64, u64)>,
    pub map: Option<Arc<Map>>,
    pub state: State,
    /// Where its disc sits in the picker's world.
    pub at: Polar,
}

impl Place {
    pub fn new(id: u32, name: String, path: PathBuf, space: Option<(u64, u64)>) -> Place {
        Place {
            id,
            name,
            path,
            space,
            map: None,
            state: State::Idle,
            at: ORIGIN,
        }
    }

    /// Bytes used: by the whole disk where that's known, else by what was scanned.
    pub fn used(&self) -> Option<u64> {
        self.space
            .map(|(_, used)| used)
            .or_else(|| self.map.as_ref().map(|m| m.root().size))
    }
}

/// Spaces the discs evenly around the middle, far enough out that
/// neighbouring rings don't touch.
pub fn arrange(places: &mut [Place]) {
    let step = TAU / places.len() as f64;
    let reach = Settings::default().root_radius + RING;
    let at = |rho, theta| Polar { rho, theta };
    let mut d = reach + 0.3;
    while places.len() > 1 && distance(at(d, 0.0), at(d, step)) < 2.0 * reach + 0.5 {
        d += 0.05;
    }
    for (i, p) in places.iter_mut().enumerate() {
        p.at = at(d, -PI / 2.0 + step * i as f64);
    }
}

/// How far the camera may wander: a little past the outermost disc.
pub fn limit(places: &[Place]) -> f64 {
    places.iter().map(|p| p.at.rho).fold(0.0, f64::max) + 1.0
}

/// Where a place's text goes: centered on its disc as drawn, and the
/// disc's radius as drawn, to size the text by.
pub struct Caption {
    pub place: usize,
    pub pos: [f32; 2],
    pub disc: f32,
}

/// Draws the picker; returns where the middle's text goes and the disk's
/// scale there.
pub fn draw(
    places: &[Place],
    camera: Polar,
    screen: Screen,
    palette: &Palette,
    alpha: f32,
    mesh: &mut Mesh,
    captions: &mut Vec<Caption>,
) -> ([f32; 2], f32) {
    let inner = Settings::default().root_radius;
    let outer = inner + RING;
    let on_screen = |z: Disk| {
        [
            screen.cx + z.x as f32 * screen.r,
            screen.cy + z.y as f32 * screen.r,
        ]
    };
    for (i, p) in places.iter().enumerate() {
        let end = p.at.rho - outer;
        let spoke = (0..=24).map(|k| {
            let rho = 0.35 + (end - 0.35) * k as f64 / 24.0;
            let theta = p.at.theta;
            on_screen(project(Polar { rho, theta }, camera))
        });
        mesh.polyline(spoke, palette.rim.fade(alpha), 1.0);

        let z = project(p.at, camera);
        let mut a = -PI / 2.0;
        for (fraction, color) in ring(p, palette) {
            let b = a + TAU * fraction;
            let inside = circle(z, inner, a, b, on_screen);
            let outside = circle(z, outer, a, b, on_screen);
            mesh.band(&inside, &outside, color.fade(alpha));
            a = b;
        }
        let disc = circle(z, inner, 0.0, TAU, on_screen);
        // A circle's hyperbolic center sits off its drawn center, toward
        // the rim; the text goes in the middle of the circle as drawn.
        let (middle, radius) = as_drawn(z, inner);
        let pos = on_screen(middle);
        mesh.band(&vec![pos; disc.len()], &disc, palette.root.fade(alpha));
        captions.push(Caption {
            place: i,
            pos,
            disc: radius as f32 * screen.r,
        });
    }
    let hub = project(ORIGIN, camera);
    (on_screen(hub), scale_at(hub) as f32)
}

/// The outer edge of a place's ring, for the one under the pointer.
pub fn outline(p: &Place, camera: Polar, screen: Screen, color: Color, mesh: &mut Mesh) {
    let edge = circle(
        project(p.at, camera),
        Settings::default().root_radius + RING,
        0.0,
        TAU,
        |z| {
            [
                screen.cx + z.x as f32 * screen.r,
                screen.cy + z.y as f32 * screen.r,
            ]
        },
    );
    mesh.polyline(edge, color, 2.0);
}

/// Points along the circle of hyperbolic radius r around disk point z.
fn circle(
    z: Disk,
    r: f64,
    a0: f64,
    a1: f64,
    on_screen: impl Fn(Disk) -> [f32; 2],
) -> Vec<[f32; 2]> {
    let k = (r / 2.0).tanh();
    let n = (((a1 - a0) / TAU) * 160.0).ceil().max(2.0) as usize;
    (0..=n)
        .map(|s| {
            let a = a0 + (a1 - a0) * s as f64 / n as f64;
            on_screen(translate(Disk::new(k * a.cos(), k * a.sin()), z))
        })
        .collect()
}

/// The center and radius on the disk, in the ordinary sense, of the circle
/// of hyperbolic radius r around z.
fn as_drawn(z: Disk, r: f64) -> (Disk, f64) {
    let k = (r / 2.0).tanh();
    let d = 1.0 - k * k * z.norm2();
    (z.scale((1.0 - k * k) / d), k * (1.0 - z.norm2()) / d)
}

/// The ring's segments as fractions of the disk: the space used outside
/// what was scanned (the system, other users), then what was scanned in the
/// colors of what fills it, then the free space.
fn ring(p: &Place, palette: &Palette) -> Vec<(f64, Color)> {
    let used = p.used().unwrap_or(0);
    let total = p.space.map_or(used, |(total, _)| total) as f64;
    let mut segments = Vec::new();
    if total > 0.0 {
        let b = p.map.as_ref().map(|m| m.breakdown(0)).unwrap_or_default();
        // A scan can add up to more than the disk has in use: clones on
        // APFS share their blocks. The colors then share the used part.
        let scanned = b.total();
        let fit = (used as f64 / scanned.max(1) as f64).min(1.0);
        if used > scanned {
            segments.push(((used - scanned) as f64 / total, palette.used));
        }
        for c in Category::ALL.into_iter().filter(|&c| b.get(c) > 0) {
            let share = b.get(c) as f64 * fit / total;
            segments.push((share, palette.categories[c as usize]));
        }
    }
    let filled: f64 = segments.iter().map(|s| s.0).sum();
    if filled < 1.0 {
        segments.push((1.0 - filled, palette.free));
    }
    segments
}

/// The place whose disc or ring is at a disk point.
pub fn hit(places: &[Place], camera: Polar, z: Disk) -> Option<usize> {
    if z.norm2() >= 1.0 {
        return None;
    }
    let at = unproject(z, camera);
    let reach = Settings::default().root_radius + RING;
    places.iter().position(|p| distance(at, p.at) <= reach)
}

/// The place in the middle of the view, if the camera is on a disc.
pub fn centered(places: &[Place], camera: Polar) -> Option<usize> {
    let r = Settings::default().root_radius;
    places.iter().position(|p| distance(camera, p.at) < r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_are_in_the_middle_of_their_discs() {
        for z in [
            Disk::new(0.0, 0.0),
            Disk::new(0.6, 0.0),
            Disk::new(-0.4, 0.7),
        ] {
            let (middle, radius) = as_drawn(z, 0.9);
            for [x, y] in circle(z, 0.9, 0.0, TAU, |p| [p.x as f32, p.y as f32]) {
                let away = (x as f64 - middle.x).hypot(y as f64 - middle.y);
                assert!((away - radius).abs() < 1e-6);
            }
        }
    }
    use crate::scene::tests::PALETTE;

    #[test]
    fn rings_keep_apart_and_always_come_full_circle() {
        let mut places: Vec<Place> = (0..7)
            .map(|i| Place::new(i, "d".into(), "/".into(), Some((1000, 400))))
            .collect();
        arrange(&mut places);
        let reach = Settings::default().root_radius + RING;
        for pair in places.windows(2) {
            assert!(distance(pair[0].at, pair[1].at) >= 2.0 * reach + 0.5);
        }
        let full = |p: &Place| ring(p, &PALETTE).iter().map(|s| s.0).sum::<f64>();
        assert!((full(&places[0]) - 1.0).abs() < 1e-9);
        // Clones: more scanned than used.
        let tree = heft_fixture::home(1, 0.1);
        places[1].space = Some((tree.disk, tree.disk / 2));
        places[1].map = Some(Arc::new(Map::from_scan(tree, Settings::default())));
        assert!((full(&places[1]) - 1.0).abs() < 1e-9);
    }
}
