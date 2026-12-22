//! What a frame is made of: triangles and lines for the GPU. Everything
//! is in points, x to the right and y down.
//!
//! A cell is θ0..θ1 × ρ0..ρ1 in the hyperbolic plane, so it's drawn as a
//! grid of small quads: as many columns as its arcs need to look round and
//! as many rows as its sides need. The projection splits into a part per
//! row and a part per column, which leaves a handful of multiplications
//! for each point.

use heft_geom::Polar;
use heft_geom::hyper::wrap;

/// Red in the lowest byte, alpha in the highest, as Metal unpacks it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(transparent)]
pub struct Color(pub u32);

impl Color {
    fn channel(self, i: u32) -> f32 {
        ((self.0 >> (8 * i)) & 0xff) as f32
    }

    pub fn mix(self, other: Color, t: f32) -> Color {
        let ch = |i| {
            let (a, b) = (self.channel(i), other.channel(i));
            ((a + (b - a) * t).round() as u32) << (8 * i)
        };
        Color(ch(0) | ch(1) | ch(2) | ch(3))
    }

    pub fn fade(self, alpha: f32) -> Color {
        let a = (self.channel(3) * alpha).round() as u32;
        Color((self.0 & 0x00ff_ffff) | (a << 24))
    }

    /// Relative luminance, 0 to 1, as WCAG defines it.
    fn luminance(self) -> f32 {
        let linear = |i| {
            let c = self.channel(i) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(0) + 0.7152 * linear(1) + 0.0722 * linear(2)
    }

    /// 1 to 21.
    pub fn contrast(self, other: Color) -> f32 {
        let (a, b) = (self.luminance() + 0.05, other.luminance() + 0.05);
        a.max(b) / a.min(b)
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub color: Color,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Line {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub color: Color,
    pub width: f32,
}

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub lines: Vec<Line>,
}

impl Mesh {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.lines.clear();
    }

    pub fn polyline(&mut self, points: impl IntoIterator<Item = [f32; 2]>, c: Color, width: f32) {
        let mut points = points.into_iter();
        let Some(mut from) = points.next() else {
            return;
        };
        for to in points {
            self.lines.push(Line {
                from,
                to,
                color: c,
                width,
            });
            from = to;
        }
    }

    /// The band between two curves with the same number of points.
    pub fn band(&mut self, a: &[[f32; 2]], b: &[[f32; 2]], color: Color) {
        let base = self.vertices.len() as u32;
        for (p, q) in a.iter().zip(b) {
            for [x, y] in [*p, *q] {
                self.vertices.push(Vertex { x, y, color });
            }
        }
        for i in 0..a.len().min(b.len()).saturating_sub(1) as u32 {
            let k = base + 2 * i;
            self.indices.extend([k, k + 1, k + 2, k + 1, k + 3, k + 2]);
        }
    }
}

/// Where the map is on screen: the disk's center and radius in points, and
/// how many pixels a point has.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Screen {
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
    pub scale: f32,
}

/// The projection for one camera (see `heft_geom::Camera`), taken apart
/// into rows (one radius) and columns (one angle).
pub struct Lens {
    at: Polar,
    cosh: f64,
    sinh: f64,
    cos: f64,
    sin: f64,
    screen: Screen,
    /// How far a drawn edge may stray from the true curve, squared.
    tolerance2: f32,
}

#[derive(Clone, Copy)]
struct Row {
    sinh: f64,
    d_sinh: f64,
    d_cosh: f64,
}

#[derive(Clone, Copy)]
struct Column {
    half2: f64,
    sin: f64,
}

/// Halvings before giving up on a curve.
const MAX_DEPTH: u32 = 12;

/// Buffers reused from cell to cell.
#[derive(Default)]
pub struct Grid {
    rows: Vec<Row>,
    columns: Vec<Column>,
    /// Row by row, the inner arc first.
    pub points: Vec<[f32; 2]>,
}

impl Grid {
    fn width(&self) -> usize {
        self.columns.len()
    }

    /// Width and height of the box around the cell.
    pub fn extent(&self) -> (f32, f32) {
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in &self.points {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (hi[0] - lo[0], hi[1] - lo[1])
    }

    pub fn fill(&self, mesh: &mut Mesh, color: Color) {
        let base = mesh.vertices.len() as u32;
        let vertices = self.points.iter().map(|&[x, y]| Vertex { x, y, color });
        mesh.vertices.extend(vertices);
        let w = self.width() as u32;
        for row in 0..self.rows.len() as u32 - 1 {
            for column in 0..w - 1 {
                let k = base + row * w + column;
                mesh.indices
                    .extend([k, k + 1, k + w, k + 1, k + w + 1, k + w]);
            }
        }
    }

    pub fn inner(&self) -> impl Iterator<Item = [f32; 2]> {
        self.points[..self.width()].iter().copied()
    }

    pub fn outer(&self) -> impl Iterator<Item = [f32; 2]> {
        self.points[self.points.len() - self.width()..]
            .iter()
            .copied()
    }

    /// The two sides, at the cell's first and last angle.
    pub fn sides(&self) -> [impl Iterator<Item = [f32; 2]>; 2] {
        [0, self.width() - 1].map(|k| self.points[k..].iter().step_by(self.width()).copied())
    }
}

impl Lens {
    pub fn new(at: Polar, screen: Screen) -> Lens {
        Lens {
            at,
            cosh: at.rho.cosh(),
            sinh: at.rho.sinh(),
            cos: at.theta.cos(),
            sin: at.theta.sin(),
            screen,
            tolerance2: (0.35 / screen.scale).powi(2),
        }
    }

    fn row(&self, rho: f64) -> Row {
        let d = rho - self.at.rho;
        Row {
            sinh: rho.sinh(),
            d_sinh: d.sinh(),
            d_cosh: d.cosh(),
        }
    }

    fn column(&self, theta: f64) -> Column {
        let phi = wrap(theta - self.at.theta);
        let half = (phi / 2.0).sin();
        Column {
            half2: half * half,
            sin: phi.sin(),
        }
    }

    /// `Camera::project`, then onto the screen.
    fn point(&self, row: &Row, column: &Column) -> [f32; 2] {
        let far = 2.0 * row.sinh * column.half2;
        let x = row.d_sinh - far * self.cosh;
        let y = row.sinh * column.sin;
        let k = self.screen.r as f64 / (1.0 + row.d_cosh + far * self.sinh);
        let (u, v) = (x * k, y * k);
        [
            self.screen.cx + (u * self.cos - v * self.sin) as f32,
            self.screen.cy + (u * self.sin + v * self.cos) as f32,
        ]
    }

    /// Works out a cell's grid.
    pub fn cell(&self, t0: f64, t1: f64, r0: f64, r1: f64, grid: &mut Grid) {
        grid.rows.clear();
        grid.columns.clear();
        grid.points.clear();
        let ends = [self.row(r0), self.row(r1)];
        // A full ring starts and ends at the same point, where the test for
        // a flat enough piece would see nothing to do, so it starts in four.
        let pieces = if t1 - t0 > 1.5 { 4 } else { 1 };
        let mut last = self.column(t0);
        grid.columns.push(last);
        for i in 0..pieces {
            let at = |k: i32| t0 + (t1 - t0) * k as f64 / pieces as f64;
            let next = self.column(at(i + 1));
            split(
                &|theta| self.column(theta),
                &|c| ends.map(|row| self.point(&row, c)),
                self.tolerance2,
                (at(i), &last),
                (at(i + 1), &next),
                0,
                &mut grid.columns,
            );
            grid.columns.push(next);
            last = next;
        }
        let sides = [grid.columns[0], last];
        grid.rows.push(ends[0]);
        split(
            &|rho| self.row(rho),
            &|row| sides.map(|c| self.point(row, &c)),
            self.tolerance2,
            (r0, &ends[0]),
            (r1, &ends[1]),
            0,
            &mut grid.rows,
        );
        grid.rows.push(ends[1]);
        for row in &grid.rows {
            let points = grid.columns.iter().map(|c| self.point(row, c));
            grid.points.extend(points);
        }
    }
}

/// Halves a stretch of rows or columns until both edges it runs along are
/// within tolerance. The edges are circular arcs on screen, so if the
/// middle of a piece is close to the chord, all of it is; a middle that
/// falls near one end says little, and is split again.
fn split<T: Copy>(
    make: &impl Fn(f64) -> T,
    points: &impl Fn(&T) -> [[f32; 2]; 2],
    tolerance2: f32,
    (a, first): (f64, &T),
    (b, last): (f64, &T),
    depth: u32,
    out: &mut Vec<T>,
) {
    let m = (a + b) / 2.0;
    let middle = make(m);
    let (from, mid, to) = (points(first), points(&middle), points(last));
    if depth >= MAX_DEPTH || (0..2).all(|k| flat(from[k], mid[k], to[k], tolerance2)) {
        return;
    }
    let next = depth + 1;
    split(
        make,
        points,
        tolerance2,
        (a, first),
        (m, &middle),
        next,
        out,
    );
    out.push(middle);
    split(make, points, tolerance2, (m, &middle), (b, last), next, out);
}

fn flat(a: [f32; 2], m: [f32; 2], b: [f32; 2], tolerance2: f32) -> bool {
    let (cx, cy) = (b[0] - a[0], b[1] - a[1]);
    let (mx, my) = (m[0] - a[0], m[1] - a[1]);
    let length2 = cx * cx + cy * cy;
    if length2 < 1e-6 {
        return mx * mx + my * my <= tolerance2;
    }
    let along = (mx * cx + my * cy) / length2;
    let off2 = (mx * cy - my * cx).powi(2) / length2;
    off2 <= tolerance2 && ((0.25..0.75).contains(&along) || length2 < 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use heft_geom::Camera;
    use std::f64::consts::TAU;

    const SCREEN: Screen = Screen {
        cx: 100.0,
        cy: 50.0,
        r: 300.0,
        scale: 2.0,
    };

    fn area(mesh: &Mesh) -> f32 {
        mesh.indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.vertices[i as usize]);
                ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0
            })
            .sum()
    }

    /// The area inside a closed outline.
    fn enclosed(points: &[[f32; 2]]) -> f32 {
        let next = points.iter().cycle().skip(1);
        let twice: f32 = points
            .iter()
            .zip(next)
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum();
        twice.abs() / 2.0
    }

    #[test]
    fn projects_like_the_shared_camera() {
        for (rho, theta) in [(0.0, 0.0), (1.3, 2.0), (12.0, -0.7), (28.0, 3.1)] {
            let at = Polar { rho, theta };
            let lens = Lens::new(at, SCREEN);
            for (dr, dt) in [(0.5, 0.0), (-0.9, 0.01), (2.0, -1e-6), (0.3, 1.0)] {
                let (rho, theta) = ((rho + dr).max(0.0), theta + dt);
                let z = Camera::new(at).project(rho, theta);
                let p = lens.point(&lens.row(rho), &lens.column(theta));
                assert!((p[0] - (100.0 + z.x as f32 * 300.0)).abs() < 1e-3);
                assert!((p[1] - (50.0 + z.y as f32 * 300.0)).abs() < 1e-3);
            }
        }
    }

    /// If quads folded over each other, their areas would add up to more
    /// than the outline holds.
    #[test]
    fn a_cells_quads_tile_it_without_folding() {
        let cells = [
            (0.0, 0.3, 0.9, 2.0),
            (0.0, 3.0, 0.9, 1.7),
            (1.0, 1.02, 3.0, 9.0),
            (-1.0, TAU - 1.0, 0.9, 1.7),
            (0.4, 0.400001, 6.0, 13.0),
        ];
        let cameras = [(0.0, 0.0), (1.3, 0.1), (4.0, 1.01), (2.0, 2.9), (12.0, 0.4)];
        for (t0, t1, r0, r1) in cells {
            for (rho, theta) in cameras {
                let lens = Lens::new(Polar { rho, theta }, SCREEN);
                let mut grid = Grid::default();
                lens.cell(t0, t1, r0, r1, &mut grid);
                let mut mesh = Mesh::default();
                grid.fill(&mut mesh, Color(!0));
                let mut outline: Vec<_> = grid.outer().collect();
                let [first, last] = grid.sides();
                let mut last: Vec<_> = last.collect();
                last.reverse();
                outline.extend(last);
                let mut inner: Vec<_> = grid.inner().collect();
                inner.reverse();
                outline.extend(inner);
                outline.extend(first);
                let (tiled, whole) = (area(&mesh), enclosed(&outline));
                assert!(
                    (tiled - whole).abs() <= 1.0 + whole * 0.01,
                    "cell {t0}..{t1} × {r0}..{r1} from {rho}, {theta}: {tiled} vs {whole}"
                );
            }
        }
    }

    #[test]
    fn a_ring_around_the_camera_is_round() {
        let at = Polar {
            rho: 6.0,
            theta: 2.5,
        };
        let lens = Lens::new(at, SCREEN);
        let mut grid = Grid::default();
        lens.cell(0.0, TAU, 5.0, 6.3, &mut grid);
        assert!(grid.columns.len() < 1000, "{}", grid.columns.len());
        // Hyperbolic circles are Euclidean ones on screen, so three points
        // give the center and every chord's middle has to be near the rim.
        let outer: Vec<_> = grid.outer().collect();
        let n = outer.len();
        let [a, b, c] = [0, n / 3, 2 * n / 3].map(|i| outer[i].map(f64::from));
        let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
        let s = [a, b, c].map(|p| p[0] * p[0] + p[1] * p[1]);
        let x = (s[0] * (b[1] - c[1]) + s[1] * (c[1] - a[1]) + s[2] * (a[1] - b[1])) / d;
        let y = (s[0] * (c[0] - b[0]) + s[1] * (a[0] - c[0]) + s[2] * (b[0] - a[0])) / d;
        let r = (a[0] - x).hypot(a[1] - y);
        for pair in outer.windows(2) {
            let mx = f64::from(pair[0][0] + pair[1][0]) / 2.0;
            let my = f64::from(pair[0][1] + pair[1][1]) / 2.0;
            assert!((r - (mx - x).hypot(my - y)).abs() < 0.3);
        }
    }

    #[test]
    fn colors_mix_and_fade() {
        let (black, white) = (Color(0xff00_0000), Color(0xffff_ffff));
        assert_eq!(black.mix(white, 0.5), Color(0xff80_8080));
        assert_eq!(white.fade(0.5), Color(0x80ff_ffff));
    }
}
