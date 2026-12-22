//! Where names go on the map, and which text can be read on a color. Lengths
//! are in points, the units text is sized in, not in physical pixels.

use std::f64::consts::TAU;

use crate::hyper::{Camera, Disk, ORIGIN, Polar, scale_at, unproject};
use crate::map::{Entry, Map};

pub struct Label {
    /// The middle of the text, from the disk's center.
    pub at: [f32; 2],
    pub size: f32,
    /// How wide the text can be. Text is level, however its cell lies.
    pub room: f32,
    /// Room for the size below the name.
    pub two_lines: bool,
}

impl Label {
    /// The label of a cell, on a disk of this radius, if there's room: at the
    /// point of the cell nearest the camera, kept a little inside its edges,
    /// so a ring wrapped around the view gets its name where you're looking.
    pub fn new(map: &Map, i: usize, camera: &Camera, radius: f32) -> Option<Label> {
        let e = &map.entries[i];
        let near = if i == 0 {
            ORIGIN
        } else {
            nearest(e, camera.at)
        };
        let z = camera.project(near.rho, near.theta);
        let unit = (scale_at(z) * radius as f64) as f32;
        let (across, deep) = if i == 0 {
            (2.0 * e.r1 as f32 * unit, 2.0 * e.r1 as f32 * unit)
        } else {
            (
                ((e.t1 - e.t0) * near.rho.sinh()) as f32 * unit,
                (e.r1 - e.r0).min(1.4) as f32 * unit,
            )
        };
        // Bigger text nearer the middle.
        let size = (11.0 + 5.0 * (1.0 - z.norm2() as f32).min(1.0)).round();
        if deep < size * 1.3 || across < 30.0 {
            return None;
        }
        let at = [z.x as f32 * radius, z.y as f32 * radius];
        let around = |half_height| level_room(e, i == 0, camera.at, radius, at, half_height);
        let (left, right) = around(size * 0.5);
        // Names slide along to where they fit, but no further. This is about
        // half of what a name takes up; whoever draws it measures exactly.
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
            at: [at[0] + shift, at[1]],
            size,
            room,
            two_lines: deep > 2.8 * size && below >= 0.75 * room.min(60.0),
        })
    }
}

/// How far a level strip around a point, this far up and down from it, can
/// reach to the left and to the right before it leaves the cell.
fn level_room(
    e: &Entry,
    root: bool,
    camera: Polar,
    radius: f32,
    [x, y]: [f32; 2],
    half_height: f32,
) -> (f32, f32) {
    const STEP: f32 = 8.0;
    const MOST: f32 = 130.0;
    let inside = |x: f32, y: f32| {
        let z = Disk::new((x / radius) as f64, (y / radius) as f64);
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

fn nearest(e: &Entry, camera: Polar) -> Polar {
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

/// The contrast between two sRGB colors, 1 to 21, as WCAG defines it.
fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let luminance = |c: [u8; 3]| {
        let [r, g, b] = c.map(|v| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (luminance(a), luminance(b));
    a.max(b) / a.min(b)
}

/// Whether the dark text reads better on a fill than the light one. Where
/// it's close, light it is: on colors of middling lightness that looks
/// clearer than the numbers say.
pub fn wants_dark_text(fill: [u8; 3], dark: [u8; 3], light: [u8; 3]) -> bool {
    contrast(fill, dark) > 1.2 * contrast(fill, light)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;

    #[test]
    fn labels_stay_in_their_cells() {
        const R: f32 = 380.0;
        let map = Map::from_scan(heft_fixture::home(1, 1.0), Settings::default());
        let mut seen = 0;
        for i in [0, 1, 3, 5, 40, 200, 900] {
            let camera = Camera::new(map.anchor(i));
            assert!(Label::new(&map, i, &camera, R).is_some(), "no label on {i}");
            for node in 0..map.entries.len() {
                let Some(l) = Label::new(&map, node, &camera, R) else {
                    continue;
                };
                for (sx, sy) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
                    let (x, y) = (l.at[0] + sx * l.room, l.at[1] + sy * l.size);
                    let z = Disk::new((x / R) as f64, (y / R) as f64);
                    assert_eq!(map.locate(unproject(z, camera.at)), node);
                }
                seen += 1;
            }
        }
        assert!(seen > 50, "{seen}");
    }

    #[test]
    fn text_is_readable_on_any_fill() {
        let (dark, light) = ([0x1d, 0x1d, 0x1f], [255; 3]);
        for v in 0..=255 {
            for fill in [[v; 3], [v, 0, 0], [0, v, 0], [0, 0, v]] {
                let text = if wants_dark_text(fill, dark, light) {
                    dark
                } else {
                    light
                };
                assert!(contrast(text, fill) >= 3.7, "{fill:?}");
            }
        }
        // heft's teal, tinted: dark would win by a hair.
        assert!(!wants_dark_text(
            [0x0a, 0x83, 0x7b],
            [0x11; 3],
            [0xf0, 0xef, 0xec]
        ));
    }

    #[test]
    fn black_on_white_has_the_most_contrast() {
        assert!((contrast([0; 3], [255; 3]) - 21.0).abs() < 0.01);
        assert!((contrast([90; 3], [90; 3]) - 1.0).abs() < 1e-6);
    }
}
