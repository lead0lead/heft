//! The disk picker: a small hyperbolic world of its own, with "This
//! computer" in the middle and Home and each disk as a disc around it. A
//! disc has exactly the map's root radius, so when one sits in the middle of
//! the view it looks just like the root of that place's map, and switching
//! between the two is a fade, not a jump.

use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::Color32;
use heft_geom::hyper::{Disk, circle_as_drawn, distance, project, scale_at, translate, unproject};
use heft_geom::{Category, Map, ORIGIN, Polar, Settings};
use heft_scan::Disk as Drive;

use crate::scene::{Cell, Screen};
use crate::theme::Theme;

/// How far the usage ring reaches beyond the disc (hyperbolic units).
const RING: f64 = 0.4;

pub enum State {
    Idle,
    Scanning,
    Failed(String),
}

pub struct Place {
    pub name: String,
    /// The folder to scan for it: a mount point, or the home folder.
    pub path: PathBuf,
    /// For disks: capacity and how much of it is used, in bytes.
    pub space: Option<(u64, u64)>,
    pub map: Option<Arc<Map>>,
    pub state: State,
    /// Where its disc sits in the picker's world.
    pub at: Polar,
}

impl Place {
    /// Bytes used: by the whole disk where that's known, else by what was scanned.
    pub fn used(&self) -> Option<u64> {
        self.space
            .map(|(_, used)| used)
            .or_else(|| self.map.as_ref().map(|m| m.entries[0].size))
    }
}

/// The places to offer: the scanned folder, unless it's a whole disk, and
/// every disk, arranged around the middle. Returns them and the index of the
/// scanned folder's place.
pub fn places(root: &Path, root_name: &str, drives: Vec<Drive>) -> (Vec<Place>, usize) {
    let place = |name: String, path: PathBuf, space| Place {
        name,
        path,
        space,
        map: None,
        state: State::Idle,
        at: ORIGIN,
    };
    let mut list = Vec::new();
    if !drives.iter().any(|d| d.mount == root) {
        list.push(place(root_name.to_owned(), root.to_owned(), None));
    }
    for d in drives {
        list.push(place(d.name, d.mount, Some((d.total, d.used))));
    }
    let here = list.iter().position(|p| p.path == root).unwrap_or(0);
    arrange(&mut list);
    (list, here)
}

/// Adds a folder that isn't inside any place as a place of its own; returns its index.
pub fn add(places: &mut Vec<Place>, path: &Path) -> usize {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    places.push(Place {
        name,
        path: path.to_owned(),
        space: None,
        map: None,
        state: State::Idle,
        at: ORIGIN,
    });
    arrange(places);
    places.len() - 1
}

/// Spaces the discs evenly around the middle, far enough out that
/// neighbouring rings don't touch.
fn arrange(places: &mut [Place]) {
    let n = places.len();
    let reach = Settings::default().root_radius + RING;
    let step = TAU / n as f64;
    let mut d = reach + 0.3;
    while n > 1
        && distance(
            Polar { rho: d, theta: 0.0 },
            Polar {
                rho: d,
                theta: step,
            },
        ) < 2.0 * reach + 0.5
    {
        d += 0.05;
    }
    for (i, p) in places.iter_mut().enumerate() {
        p.at = Polar {
            rho: d,
            theta: -PI / 2.0 + step * i as f64,
        };
    }
}

/// How far the camera may wander: a little past the outermost disc.
pub fn limit(places: &[Place]) -> f64 {
    places.iter().map(|p| p.at.rho).fold(0.0, f64::max) + 1.0
}

/// The picker as seen from a camera, in screen pixels.
pub struct Picture {
    /// Ring segments and discs; `node` is the place's index.
    pub cells: Vec<Cell>,
    /// The outer edge of the hovered place's ring.
    pub edge: Option<Cell>,
    /// Lines from the middle out to each place.
    pub spokes: Vec<Vec<[f32; 2]>>,
    /// Where "This computer" goes, and the disk's scale there.
    pub hub: ([f32; 2], f32),
    pub captions: Vec<Caption>,
}

/// Where a place's text goes: centered on its disc as drawn, and the
/// disc's radius as drawn, to size the text by.
pub struct Caption {
    pub place: usize,
    pub pos: [f32; 2],
    pub disc: f32,
}

pub fn draw(
    places: &[Place],
    camera: Polar,
    screen: Screen,
    theme: &Theme,
    hovered: Option<usize>,
) -> Picture {
    let inner = Settings::default().root_radius;
    let outer = inner + RING;
    let mut picture = Picture {
        cells: Vec::new(),
        edge: None,
        spokes: Vec::new(),
        hub: ([0.0, 0.0], 0.0),
        captions: Vec::new(),
    };

    for p in places {
        let end = p.at.rho - outer;
        let spoke = (0..=24)
            .map(|i| {
                let rho = 0.35 + (end - 0.35) * i as f64 / 24.0;
                screen.point(project(
                    Polar {
                        rho,
                        theta: p.at.theta,
                    },
                    camera,
                ))
            })
            .collect();
        picture.spokes.push(spoke);
    }
    let hub = project(ORIGIN, camera);
    picture.hub = (screen.point(hub), scale_at(hub) as f32);

    for (i, p) in places.iter().enumerate() {
        let z = project(p.at, camera);
        let around = |r: f64, a0: f64, a1: f64, out: &mut Vec<[f32; 2]>| {
            let k = (r / 2.0).tanh();
            let n = (((a1 - a0) / TAU) * 96.0).ceil().max(2.0) as usize;
            for s in 0..=n {
                let a = a0 + (a1 - a0) * s as f64 / n as f64;
                out.push(screen.point(translate(Disk::new(k * a.cos(), k * a.sin()), z)));
            }
        };

        let mut a = -PI / 2.0;
        for (fraction, fill) in ring(p, theme) {
            let b = a + TAU * fraction;
            let mut outline = Vec::new();
            around(outer, a, b, &mut outline);
            let mut inside = Vec::new();
            around(inner, a, b, &mut inside);
            outline.extend(inside.into_iter().rev());
            picture.cells.push(Cell {
                node: i,
                outline,
                fill,
                gap: false,
            });
            a = b;
        }
        let mut disc = Vec::new();
        around(inner, 0.0, TAU, &mut disc);
        let (middle, radius) = circle_as_drawn(z, inner);
        picture.cells.push(Cell {
            node: i,
            outline: disc,
            fill: theme.root,
            gap: false,
        });
        if hovered == Some(i) {
            let mut edge = Vec::new();
            around(outer, 0.0, TAU, &mut edge);
            picture.edge = Some(Cell {
                node: i,
                outline: edge,
                fill: Color32::TRANSPARENT,
                gap: false,
            });
        }
        picture.captions.push(Caption {
            place: i,
            pos: screen.point(middle),
            disc: radius as f32 * screen.r,
        });
    }
    picture
}

/// The ring's segments as fractions of the disk: the space used outside
/// what was scanned (the system, other users), then what was scanned in the
/// colors of what fills it, then the free space.
fn ring(p: &Place, theme: &Theme) -> Vec<(f64, Color32)> {
    let mut segments = Vec::new();
    let used = p.used().unwrap_or(0);
    let total = p.space.map_or(used, |(total, _)| total);
    if total > 0 {
        match &p.map {
            Some(map) => {
                let b = map.breakdown(0);
                let scanned = b.total();
                // A scan can add up to more than the disk has in use: copies
                // on btrfs and XFS can share their blocks. The colors then
                // share the used part.
                let fit = (used as f64 / scanned.max(1) as f64).min(1.0);
                if used > scanned {
                    segments.push(((used - scanned) as f64 / total as f64, theme.used));
                }
                for c in Category::ALL {
                    if b.get(c) > 0 {
                        segments.push((b.get(c) as f64 * fit / total as f64, theme.category(c)));
                    }
                }
            }
            None => segments.push((used as f64 / total as f64, theme.used)),
        }
    }
    let filled: f64 = segments.iter().map(|s| s.0).sum();
    if filled < 1.0 {
        segments.push((1.0 - filled, theme.free));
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

    fn drive(name: &str, mount: &str) -> Drive {
        Drive {
            name: name.to_owned(),
            mount: PathBuf::from(mount),
            device: String::new(),
            fs: "ext4".to_owned(),
            total: 1000,
            used: 400,
        }
    }

    #[test]
    fn the_scanned_folder_is_its_own_place_unless_it_is_a_disk() {
        let drives = || vec![drive("System", "/"), drive("Games", "/mnt/games")];
        let (list, here) = places(Path::new("/home/sam"), "Home", drives());
        assert_eq!(list.len(), 3);
        assert_eq!(list[here].name, "Home");
        let (list, here) = places(Path::new("/mnt/games"), "games", drives());
        assert_eq!(list.len(), 2);
        assert_eq!(list[here].name, "Games");
    }

    #[test]
    fn rings_do_not_touch_and_fill_the_whole_circle() {
        let drives = (0..7).map(|i| drive("d", &format!("/mnt/{i}"))).collect();
        let (list, _) = places(Path::new("/home/sam"), "Home", drives);
        let reach = Settings::default().root_radius + RING;
        for pair in list.windows(2) {
            assert!(distance(pair[0].at, pair[1].at) >= 2.0 * reach + 0.5);
        }
        let total: f64 = ring(&list[1], &Theme::light()).iter().map(|s| s.0).sum();
        assert!((total - 1.0).abs() < 1e-12);
    }
}
