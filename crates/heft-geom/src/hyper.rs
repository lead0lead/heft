//! Hyperbolic plane geometry for the map. World points are polar
//! coordinates (ρ, θ) around the root. The camera is a world point too; the
//! view translates it to the center of the Poincaré disk without turning
//! anything, so north stays north however you pan.
//!
//! Folders can sit 20–30 units from the root, where the usual matrix
//! approach loses all precision: it subtracts numbers near e^ρ from each
//! other. The formulas below are rearranged so nothing large cancels. What
//! remains is the angle itself: an f64 resolves about 1e−15 rad, which at
//! ρ = 28 is 5e−4 units along a ring (a tenth of a pixel), and doubles every
//! 0.7 units further out.

use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Polar {
    pub rho: f64,
    pub theta: f64,
}

/// A point in the Poincaré disk, also used as a complex number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disk {
    pub x: f64,
    pub y: f64,
}

pub const ORIGIN: Polar = Polar {
    rho: 0.0,
    theta: 0.0,
};

impl Disk {
    pub const ZERO: Disk = Disk { x: 0.0, y: 0.0 };

    pub fn new(x: f64, y: f64) -> Disk {
        Disk { x, y }
    }

    pub fn norm2(self) -> f64 {
        self.x * self.x + self.y * self.y
    }

    pub fn norm(self) -> f64 {
        self.norm2().sqrt()
    }

    pub fn scale(self, k: f64) -> Disk {
        Disk::new(self.x * k, self.y * k)
    }
}

impl std::ops::Neg for Disk {
    type Output = Disk;
    fn neg(self) -> Disk {
        Disk::new(-self.x, -self.y)
    }
}

/// Angle into (−π, π].
pub fn wrap(a: f64) -> f64 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    }
    if a <= -PI {
        a += TAU;
    }
    a
}

/// Where a world point appears in the disk, seen from camera `c`.
pub fn project(p: Polar, c: Polar) -> Disk {
    Camera::new(c).project(p.rho, p.theta)
}

/// The world point that appears at disk point z, seen from camera `c`.
pub fn unproject(z: Disk, c: Polar) -> Polar {
    let (sin, cos) = c.theta.sin_cos();
    let u = z.x * cos + z.y * sin;
    let v = -z.x * sin + z.y * cos;
    let r2 = (u * u + v * v).min(1.0 - 1e-12);
    let k = 1.0 / (1.0 - r2);
    let big_x = 2.0 * u * k;
    let big_y = 2.0 * v * k;
    let big_t = (1.0 + r2) * k;
    let x = c.rho.cosh() * big_x + c.rho.sinh() * big_t;
    Polar {
        rho: x.hypot(big_y).asinh(),
        theta: wrap(big_y.atan2(x) + c.theta),
    }
}

/// Hyperbolic distance between two world points, stable when they're close and far out.
pub fn distance(a: Polar, b: Polar) -> f64 {
    let s = (wrap(a.theta - b.theta) / 2.0).sin();
    let cosh_d = (a.rho - b.rho).cosh() + 2.0 * a.rho.sinh() * b.rho.sinh() * s * s;
    cosh_d.max(1.0).acosh()
}

/// The distance from `c` to the nearest point of the cell θ0..θ1 × ρ0..ρ1
/// (ρ1 may be infinite: a cell's whole subtree). Used to skip what's too
/// far away to see, so it has to be tight: a loose bound lets in thousands
/// of invisible cells.
pub fn wedge_distance(c: Polar, theta0: f64, theta1: f64, rho0: f64, rho1: f64) -> f64 {
    let mut gap = 0.0;
    let width = theta1 - theta0;
    if width < TAU {
        let into = (c.theta - theta0).rem_euclid(TAU);
        if into > width {
            gap = (into - width).min(TAU - into);
        }
    }
    let clamp = |rho: f64| rho.max(rho0).min(rho1);
    if gap == 0.0 {
        return (c.rho - clamp(c.rho)).abs();
    }
    // Nearest point on the nearer edge ray: the foot of the perpendicular,
    // at tanh ρ = tanh ρc · cos(gap), or the end of the edge if that's
    // outside the cell.
    let foot = if gap.cos() > 0.0 {
        (c.rho.tanh() * gap.cos()).atanh()
    } else {
        0.0
    };
    let rho = clamp(foot);
    if rho == foot {
        return (c.rho.sinh() * gap.sin()).asinh();
    }
    let s = (gap / 2.0).sin();
    ((rho - c.rho).cosh() + 2.0 * c.rho.sinh() * rho.sinh() * s * s).acosh()
}

/// How far around (radians, either side of the camera's own angle) anything
/// beyond radius rho0 can be and still lie within `reach` of the camera, or
/// None if nothing can. Lets a folder with thousands of children visit only
/// the ones in that window. The distance to a ray grows with its angle from
/// the camera, so a bisection finds the edge.
pub fn visible_spread(c: Polar, rho0: f64, reach: f64) -> Option<f64> {
    let at = |gap: f64| wedge_distance(c, c.theta + gap, c.theta + gap, rho0, f64::INFINITY);
    if at(PI) <= reach {
        return Some(PI);
    }
    if at(0.0) > reach {
        return None;
    }
    let (mut lo, mut hi) = (0.0, PI);
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if at(mid) <= reach {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(hi)
}

/// The disk translation z ↦ (z + a) / (1 + āz), which moves 0 to a.
pub fn translate(z: Disk, a: Disk) -> Disk {
    let nx = z.x + a.x;
    let ny = z.y + a.y;
    let dx = 1.0 + a.x * z.x + a.y * z.y;
    let dy = a.x * z.y - a.y * z.x;
    let d = dx * dx + dy * dy;
    Disk::new((nx * dx + ny * dy) / d, (ny * dx - nx * dy) / d)
}

/// The camera position that shows world point `grabbed` at disk point `to`,
/// starting from the camera `camera`, where it shows at `from`. Used for
/// every step of a drag, so the grabbed point stays under the pointer.
pub fn follow(grabbed: Polar, from: Disk, to: Disk, camera: Polar) -> Polar {
    // First the plain slide along the geodesic through both points:
    // M = τ_from ∘ τ_d ∘ τ_−from with d = τ_−from(to); the center moves to
    // M⁻¹(0) = τ_from(τ_−d(−from)).
    let d = translate(to, -from);
    let mut guess = unproject(translate(translate(-from, -d), from), camera);
    // That slide turns the view slightly, but the view never turns, so the
    // point lands a little around the circle from `to` (its distance is
    // right). Move the camera around the point until the direction matches:
    // a secant search, since turning the camera by an angle turns the
    // apparent direction by a bit more (holonomy).
    let angle_of = |z: Disk| z.y.atan2(z.x);
    let target = angle_of(to);
    let mut gain = 1.0;
    for _ in 0..6 {
        let now = project(grabbed, guess);
        let err = wrap(target - angle_of(now));
        if err.abs() < 1e-12 {
            break;
        }
        let turn = err / gain;
        let (sn, c) = turn.sin_cos();
        let rel = -now;
        let next = unproject(
            translate(
                Disk::new(rel.x * c - rel.y * sn, rel.x * sn + rel.y * c),
                now,
            ),
            guess,
        );
        let moved = wrap(angle_of(project(grabbed, next)) - angle_of(now));
        if moved.abs() > 1e-15 {
            gain = moved / turn;
        }
        guess = next;
    }
    guess
}

/// The point a fraction t of the way from the center to disk point w, along the geodesic.
pub fn towards(w: Disk, t: f64) -> Disk {
    let r = w.norm();
    if r < 1e-15 {
        return Disk::ZERO;
    }
    let k = (t * r.min(1.0 - 1e-15).atanh()).tanh() / r;
    w.scale(k)
}

/// Disk length of one hyperbolic unit at disk point z.
pub fn scale_at(z: Disk) -> f64 {
    (1.0 - z.norm2()) / 2.0
}

/// The center and radius on the disk, in the ordinary sense, of the circle
/// of hyperbolic radius r around z. The center sits off z, away from the
/// rim.
pub fn circle_as_drawn(z: Disk, r: f64) -> (Disk, f64) {
    let k = (r / 2.0).tanh();
    let d = 1.0 - k * k * z.norm2();
    (z.scale((1.0 - k * k) / d), k * (1.0 - z.norm2()) / d)
}

/// Projection for one camera, with everything about the camera computed
/// once. Cell edges are arcs (fixed ρ) or radial lines (fixed θ).
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub at: Polar,
    cosh: f64,
    sinh: f64,
    cos: f64,
    sin: f64,
}

impl Camera {
    pub fn new(at: Polar) -> Camera {
        Camera {
            at,
            cosh: at.rho.cosh(),
            sinh: at.rho.sinh(),
            cos: at.theta.cos(),
            sin: at.theta.sin(),
        }
    }

    pub fn project(&self, rho: f64, theta: f64) -> Disk {
        let phi = wrap(theta - self.at.theta);
        let s = (phi / 2.0).sin();
        let s2 = s * s;
        let sinh_p = rho.sinh();
        let d = rho - self.at.rho;
        // The point rotated so the camera lies on the x axis, then moved
        // along it by −ρc, with cos φ = 1 − 2 sin²(φ/2) so no large terms
        // cancel.
        let x = d.sinh() - 2.0 * sinh_p * self.cosh * s2;
        let y = sinh_p * phi.sin();
        let t = d.cosh() + 2.0 * sinh_p * self.sinh * s2;
        let k = 1.0 / (1.0 + t);
        let (u, v) = (x * k, y * k);
        Disk::new(u * self.cos - v * self.sin, u * self.sin + v * self.cos)
    }

    /// Points along the arc at radius rho from theta0 to theta1, ends
    /// included, sampled where the arc bends on screen (see `curve`).
    pub fn arc(
        &self,
        rho: f64,
        theta0: f64,
        theta1: f64,
        to_screen: impl Fn(Disk) -> [f32; 2],
        out: &mut Vec<[f32; 2]>,
    ) {
        curve(
            |a| to_screen(self.project(rho, a)),
            theta0,
            theta1,
            true,
            out,
        );
    }

    /// Points along the radial line at theta from rho0 to rho1, ends excluded.
    pub fn radial(
        &self,
        theta: f64,
        rho0: f64,
        rho1: f64,
        to_screen: impl Fn(Disk) -> [f32; 2],
        out: &mut Vec<[f32; 2]>,
    ) {
        curve(
            |r| to_screen(self.project(r, theta)),
            rho0,
            rho1,
            false,
            out,
        );
    }
}

/// How far (screen units) a drawn edge may stray from the true curve.
const TOLERANCE: f32 = 0.35;
/// Halvings before giving up on a segment; 2^14 points is far beyond any screen.
const MAX_DEPTH: u32 = 14;

/// Samples a curve on screen where it bends, not evenly: a ring that wraps
/// around the camera is huge on one side and a sliver on the other, and
/// even spacing either draws it as a polygon or wastes thousands of points.
/// Arcs and radial lines are hyperbolic circles and geodesics, which project
/// to circular arcs, so they never bend back on themselves: if a segment's
/// midpoint is within tolerance of the chord, the whole segment is.
fn curve(f: impl Fn(f64) -> [f32; 2], a: f64, b: f64, ends: bool, out: &mut Vec<[f32; 2]>) {
    let start = f(a);
    if ends {
        out.push(start);
    }
    // A few fixed pieces first: a full ring starts and ends at the same
    // point, where the chord test alone would see nothing to do.
    const PIECES: usize = 4;
    let mut prev = start;
    for i in 1..=PIECES {
        let s0 = a + (b - a) * (i - 1) as f64 / PIECES as f64;
        let s1 = a + (b - a) * i as f64 / PIECES as f64;
        let next = f(s1);
        subdivide(&f, s0, s1, prev, next, 0, out);
        if i < PIECES || ends {
            out.push(next);
        }
        prev = next;
    }
}

fn subdivide(
    f: &impl Fn(f64) -> [f32; 2],
    a: f64,
    b: f64,
    pa: [f32; 2],
    pb: [f32; 2],
    depth: u32,
    out: &mut Vec<[f32; 2]>,
) {
    if depth >= MAX_DEPTH {
        return;
    }
    let m = (a + b) / 2.0;
    let pm = f(m);
    let (cx, cy) = (pb[0] - pa[0], pb[1] - pa[1]);
    let len2 = cx * cx + cy * cy;
    let (mx, my) = (pm[0] - pa[0], pm[1] - pa[1]);
    // How far the midpoint is from the chord, and where along it it falls.
    // Near the camera the parameter is very uneven on screen, so a midpoint
    // close to the chord but near one end says little about the middle.
    let along = if len2 > 0.0 {
        (mx * cx + my * cy) / len2
    } else {
        0.5
    };
    let off2 = if len2 > 0.0 {
        (mx * cy - my * cx).powi(2) / len2
    } else {
        mx * mx + my * my
    };
    let central = along > 0.25 && along < 0.75;
    if off2 <= TOLERANCE * TOLERANCE && (central || len2 < 1.0) {
        return;
    }
    subdivide(f, a, m, pa, pm, depth + 1, out);
    out.push(pm);
    subdivide(f, m, b, pm, pb, depth + 1, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMERAS: [Polar; 4] = [
        Polar {
            rho: 0.0,
            theta: 0.0,
        },
        Polar {
            rho: 1.3,
            theta: 2.0,
        },
        Polar {
            rho: 12.0,
            theta: -0.7,
        },
        Polar {
            rho: 28.0,
            theta: 3.1,
        },
    ];

    fn close(a: f64, b: f64, eps: f64) {
        assert!((a - b).abs() < eps, "{a} vs {b}");
    }

    #[test]
    fn camera_sits_in_the_middle() {
        for c in CAMERAS {
            assert!(project(c, c).norm() < 1e-9);
        }
    }

    #[test]
    fn disk_radius_is_tanh_of_half_the_distance() {
        for c in CAMERAS {
            for (dr, dt) in [(0.5, 0.0), (-1.0, 0.01), (2.0, -1e-6), (0.3, 1e-9)] {
                let p = Polar {
                    rho: c.rho + dr,
                    theta: c.theta + dt,
                };
                close(project(p, c).norm(), (distance(p, c) / 2.0).tanh(), 1e-9);
            }
        }
    }

    #[test]
    fn keeps_precision_28_units_out() {
        let c = Polar {
            rho: 28.0,
            theta: 1.0,
        };
        let p = Polar {
            rho: 28.0,
            theta: 1.0 + 0.5 / 28f64.sinh(),
        };
        close(project(p, c).norm(), (distance(p, c) / 2.0).tanh(), 1e-9);
        assert!(distance(p, c) > 0.49);
    }

    #[test]
    fn unproject_undoes_project() {
        for c in CAMERAS {
            for z in [
                Disk::new(0.1, -0.2),
                Disk::new(-0.6, 0.3),
                Disk::new(0.0, 0.9),
            ] {
                let back = project(unproject(z, c), c);
                // Far out, angles only resolve so finely (see the module docs).
                let eps = if c.rho > 20.0 { 1e-3 } else { 1e-9 };
                close(back.x, z.x, eps);
                close(back.y, z.y, eps);
            }
        }
    }

    #[test]
    fn north_stays_up() {
        for rho in [1.0, 5.0, 20.0] {
            let z = project(
                ORIGIN,
                Polar {
                    rho,
                    theta: PI / 2.0,
                },
            );
            close(z.x, 0.0, 1e-9);
            assert!(z.y < 0.0);
        }
    }

    #[test]
    fn a_drag_keeps_the_grabbed_point_under_the_pointer() {
        let c = Polar {
            rho: 3.0,
            theta: 0.4,
        };
        let (from, to) = (Disk::new(0.2, -0.1), Disk::new(0.35, 0.05));
        let grabbed = unproject(from, c);
        let now = project(grabbed, follow(grabbed, from, to, c));
        close(now.x, to.x, 1e-9);
        close(now.y, to.y, 1e-9);
    }

    #[test]
    fn a_glide_moves_evenly_along_the_geodesic() {
        let w = Disk::new(0.6, 0.2);
        let half = towards(w, 0.5);
        let d = |z: Disk| 2.0 * z.norm().atanh();
        close(d(half), d(w) / 2.0, 1e-12);
        close(half.y / half.x, w.y / w.x, 1e-12);
    }

    #[test]
    fn cell_distance_matches_brute_force() {
        let cases = [
            (
                Polar {
                    rho: 4.0,
                    theta: 1.0,
                },
                1.1,
                1.3,
                3.0,
                5.0,
            ),
            (
                Polar {
                    rho: 4.0,
                    theta: 1.0,
                },
                1.5,
                2.5,
                0.5,
                2.0,
            ),
            (
                Polar {
                    rho: 0.5,
                    theta: 3.0,
                },
                0.2,
                0.6,
                1.0,
                6.0,
            ),
            (
                Polar {
                    rho: 9.0,
                    theta: 0.001,
                },
                0.0012,
                0.0013,
                7.0,
                8.5,
            ),
            (
                Polar {
                    rho: 6.0,
                    theta: 2.0,
                },
                1.9,
                2.1,
                2.0,
                3.0,
            ),
        ];
        for (c, t0, t1, r0, r1) in cases {
            let mut best = f64::INFINITY;
            for i in 0..=400 {
                for j in 0..=400 {
                    let p = Polar {
                        rho: r0 + (r1 - r0) * i as f64 / 400.0,
                        theta: t0 + (t1 - t0) * j as f64 / 400.0,
                    };
                    best = best.min(distance(c, p));
                }
            }
            close(wedge_distance(c, t0, t1, r0, r1), best, 1e-2);
        }
    }

    #[test]
    fn visible_spread_separates_near_from_far() {
        for (c, rho0) in [
            (
                Polar {
                    rho: 4.0,
                    theta: 1.0,
                },
                5.0,
            ),
            (
                Polar {
                    rho: 9.0,
                    theta: -2.0,
                },
                8.5,
            ),
            (
                Polar {
                    rho: 0.5,
                    theta: 0.0,
                },
                3.0,
            ),
        ] {
            let spread = visible_spread(c, rho0, 6.0).unwrap();
            let mut g = 0.001;
            while g < PI {
                let near = wedge_distance(c, c.theta + g, c.theta + g, rho0, f64::INFINITY) <= 6.0;
                if g < spread - 1e-9 {
                    assert!(near);
                }
                if g > spread + 1e-9 {
                    assert!(!near);
                }
                g *= 1.3;
            }
        }
    }

    #[test]
    fn a_ring_around_the_camera_is_drawn_within_a_pixel() {
        let cam = Camera::new(Polar {
            rho: 6.0,
            theta: 2.5,
        });
        let screen = |z: Disk| [(100.0 + z.x * 300.0) as f32, (50.0 + z.y * 300.0) as f32];
        let mut out = Vec::new();
        cam.arc(6.3, 0.0, TAU, screen, &mut out);
        assert!(out.len() < 2000);
        for pair in out.windows(2) {
            let mid = [
                (pair[0][0] + pair[1][0]) / 2.0,
                (pair[0][1] + pair[1][1]) / 2.0,
            ];
            let dist = |t: f64| {
                let p = screen(cam.project(6.3, t));
                ((p[0] - mid[0]) as f64).hypot((p[1] - mid[1]) as f64)
            };
            let n = 20_000;
            let k = (0..=n)
                .min_by(|&a, &b| {
                    dist(TAU * a as f64 / n as f64).total_cmp(&dist(TAU * b as f64 / n as f64))
                })
                .unwrap();
            let best = (-1000..=1000)
                .map(|j| dist(TAU * (k as f64 + j as f64 / 1000.0) / n as f64))
                .fold(f64::INFINITY, f64::min);
            assert!(best < TOLERANCE as f64 * 1.5, "{best}");
        }
    }

    #[test]
    fn circles_are_drawn_around_their_drawn_center() {
        for z in [
            Disk::new(0.0, 0.0),
            Disk::new(0.6, 0.0),
            Disk::new(-0.4, 0.7),
        ] {
            let (middle, radius) = circle_as_drawn(z, 0.9);
            let k = (0.9f64 / 2.0).tanh();
            for s in 0..12 {
                let a = TAU * s as f64 / 12.0;
                let p = translate(Disk::new(k * a.cos(), k * a.sin()), z);
                let away = (p.x - middle.x).hypot(p.y - middle.y);
                assert!((away - radius).abs() < 1e-9);
            }
        }
    }
}
