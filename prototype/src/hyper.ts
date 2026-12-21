// Hyperbolic plane geometry for the map. World points are given in polar
// coordinates (ρ, θ) around the root. The camera is a world point too; the
// view translates it to the center of the Poincaré disk without turning
// anything, so north stays north however you pan (as in the calendar).
//
// Folders can sit 20–30 units from the root, where the usual matrix
// approach loses all precision: it subtracts numbers near e^ρ from each
// other. The formulas below are rearranged so nothing large cancels. What
// remains is the angle itself: a double resolves about 1e−15 rad, which at
// ρ = 28 is 5e−4 units along a ring (a tenth of a pixel), and doubles every
// 0.7 units further out.

export interface Polar {
  rho: number;
  theta: number;
}

export interface Disk {
  x: number;
  y: number;
}

export const ORIGIN: Polar = { rho: 0, theta: 0 };

const TAU = 2 * Math.PI;

/** Angle into (−π, π]. */
export function wrap(a: number): number {
  a = a % TAU;
  if (a > Math.PI) a -= TAU;
  if (a <= -Math.PI) a += TAU;
  return a;
}

/** Where a world point appears in the disk, seen from camera `c`. */
export function project(p: Polar, c: Polar): Disk {
  const phi = wrap(p.theta - c.theta);
  const s = Math.sin(phi / 2);
  const s2 = s * s;
  const sinhP = Math.sinh(p.rho);
  // The point rotated so the camera lies on the x axis, then moved along it
  // by −ρc, expanded with cos φ = 1 − 2 sin²(φ/2) so no large terms cancel.
  const x = Math.sinh(p.rho - c.rho) - 2 * sinhP * Math.cosh(c.rho) * s2;
  const y = sinhP * Math.sin(phi);
  const t = Math.cosh(p.rho - c.rho) + 2 * sinhP * Math.sinh(c.rho) * s2;
  const k = 1 / (1 + t);
  const u = x * k;
  const v = y * k;
  const cos = Math.cos(c.theta);
  const sin = Math.sin(c.theta);
  return { x: u * cos - v * sin, y: u * sin + v * cos };
}

/** The world point that appears at disk point z, seen from camera `c`. */
export function unproject(z: Disk, c: Polar): Polar {
  const cos = Math.cos(c.theta);
  const sin = Math.sin(c.theta);
  const u = z.x * cos + z.y * sin;
  const v = -z.x * sin + z.y * cos;
  const r2 = Math.min(u * u + v * v, 1 - 1e-12);
  const k = 1 / (1 - r2);
  const X = 2 * u * k;
  const Y = 2 * v * k;
  const T = (1 + r2) * k;
  const x = Math.cosh(c.rho) * X + Math.sinh(c.rho) * T;
  return { rho: Math.asinh(Math.hypot(x, Y)), theta: wrap(Math.atan2(Y, x) + c.theta) };
}

/** Hyperbolic distance between two world points, stable when they're close and far out. */
export function distance(a: Polar, b: Polar): number {
  const s = Math.sin(wrap(a.theta - b.theta) / 2);
  const coshD = Math.cosh(a.rho - b.rho) + 2 * Math.sinh(a.rho) * Math.sinh(b.rho) * s * s;
  return Math.acosh(Math.max(1, coshD));
}

/**
 * The distance from `c` to the nearest point of the cell θ0..θ1 × rho0..rho1
 * (rho1 may be Infinity: a cell's whole subtree). Used to skip what's too
 * far away to see, so it has to be tight: a loose bound lets in thousands
 * of invisible cells.
 */
export function wedgeDistance(c: Polar, theta0: number, theta1: number, rho0: number, rho1 = Infinity): number {
  let gap = 0;
  if (theta1 - theta0 < TAU) {
    const into = (((c.theta - theta0) % TAU) + TAU) % TAU;
    const width = theta1 - theta0;
    if (into > width) gap = Math.min(into - width, TAU - into);
  }
  const clamp = (rho: number) => Math.min(rho1, Math.max(rho0, rho));
  if (gap === 0) return Math.abs(c.rho - clamp(c.rho));
  // Nearest point on the nearer edge ray: the foot of the perpendicular,
  // at tanh ρ = tanh ρc · cos(gap), or the end of the edge if that's
  // outside the cell.
  const foot = Math.cos(gap) > 0 ? Math.atanh(Math.tanh(c.rho) * Math.cos(gap)) : 0;
  const rho = clamp(foot);
  if (rho === foot) return Math.asinh(Math.sinh(c.rho) * Math.sin(gap));
  const s = Math.sin(gap / 2);
  return Math.acosh(Math.cosh(rho - c.rho) + 2 * Math.sinh(c.rho) * Math.sinh(rho) * s * s);
}

/**
 * How far around (radians, either side of the camera's own angle) anything
 * beyond radius rho0 can be and still lie within `reach` of the camera.
 * Lets a folder with thousands of children visit only the ones in that
 * window. The distance to a ray grows with its angle from the camera, so a
 * bisection finds the edge.
 */
export function visibleSpread(c: Polar, rho0: number, reach: number): number {
  const at = (gap: number) => wedgeDistance(c, c.theta + gap, c.theta + gap, rho0);
  if (at(Math.PI) <= reach) return Math.PI;
  if (at(0) > reach) return -1;
  let lo = 0;
  let hi = Math.PI;
  for (let i = 0; i < 40; i++) {
    const mid = (lo + hi) / 2;
    if (at(mid) <= reach) lo = mid;
    else hi = mid;
  }
  return hi;
}

/** The disk translation z ↦ (z + a) / (1 + āz), which moves 0 to a. */
export function translate(z: Disk, a: Disk): Disk {
  const nx = z.x + a.x;
  const ny = z.y + a.y;
  // 1 + āz
  const dx = 1 + a.x * z.x + a.y * z.y;
  const dy = a.x * z.y - a.y * z.x;
  const d = dx * dx + dy * dy;
  return { x: (nx * dx + ny * dy) / d, y: (ny * dx - nx * dy) / d };
}

const neg = (p: Disk): Disk => ({ x: -p.x, y: -p.y });

/**
 * The camera position that shows world point `grabbed` at disk point `to`,
 * starting from the camera `camera`, where it shows at `from`. Used for
 * every step of a drag, so the grabbed point stays under the pointer.
 */
export function follow(grabbed: Polar, from: Disk, to: Disk, camera: Polar): Polar {
  // First the plain slide along the geodesic through both points:
  // M = τ_from ∘ τ_d ∘ τ_−from with d = τ_−from(to); the center moves to
  // M⁻¹(0) = τ_from(τ_−d(−from)).
  const d = translate(to, neg(from));
  let guess = unproject(translate(translate(neg(from), neg(d)), from), camera);
  // That slide turns the view slightly, but the view never turns, so the
  // point lands a little around the circle from `to` (its distance is
  // right). Move the camera around the point until the direction matches:
  // a secant search, since turning the camera by an angle turns the
  // apparent direction by a bit more (holonomy again).
  const angleOf = (z: Disk) => Math.atan2(z.y, z.x);
  const target = angleOf(to);
  let gain = 1;
  for (let i = 0; i < 6; i++) {
    const now = project(grabbed, guess);
    const err = wrap(target - angleOf(now));
    if (Math.abs(err) < 1e-12) break;
    const turn = err / gain;
    const c = Math.cos(turn);
    const sn = Math.sin(turn);
    const rel = neg(now);
    const next = unproject(translate({ x: rel.x * c - rel.y * sn, y: rel.x * sn + rel.y * c }, now), guess);
    const moved = wrap(angleOf(project(grabbed, next)) - angleOf(now));
    if (Math.abs(moved) > 1e-15) gain = moved / turn;
    guess = next;
  }
  return guess;
}

/** The point a fraction t of the way from the center to disk point w, along the geodesic. */
export function towards(w: Disk, t: number): Disk {
  const r = Math.hypot(w.x, w.y);
  if (r < 1e-15) return { x: 0, y: 0 };
  const k = Math.tanh(t * Math.atanh(Math.min(r, 1 - 1e-15))) / r;
  return { x: w.x * k, y: w.y * k };
}

/** Disk length of one hyperbolic unit at disk point z. */
export const scaleAt = (z: Disk) => (1 - (z.x * z.x + z.y * z.y)) / 2;

/** How far (px) a drawn edge may stray from the true curve. */
const TOLERANCE_PX = 0.35;
/** Halvings before giving up on a segment; 2^14 points is far beyond any screen. */
const MAX_DEPTH = 14;

/**
 * Projection for one camera, with everything about the camera computed
 * once, and adaptive outlines for the two kinds of edge a cell has: arcs
 * (fixed ρ) and radial lines (fixed θ).
 *
 * An edge is sampled where it's curved on screen, not evenly: a ring that
 * wraps around the camera is huge on one side and a sliver on the other,
 * and even spacing either draws it as a polygon or wastes thousands of
 * points. Both kinds of edge are geodesics or hyperbolic circles, which
 * project to circular arcs in the disk, so they never bend back on
 * themselves: if a segment's midpoint is within tolerance of the chord,
 * the whole segment is.
 */
export class Projector {
  private coshC: number;
  private sinhC: number;
  private cosT: number;
  private sinT: number;

  constructor(
    private camera: Polar,
    private cx: number,
    private cy: number,
    private R: number,
  ) {
    this.coshC = Math.cosh(camera.rho);
    this.sinhC = Math.sinh(camera.rho);
    this.cosT = Math.cos(camera.theta);
    this.sinT = Math.sin(camera.theta);
  }

  /** Screen position of a world point (same as project, with the camera's terms cached). */
  screen(rho: number, theta: number): [number, number] {
    const phi = wrap(theta - this.camera.theta);
    const s = Math.sin(phi / 2);
    const s2 = s * s;
    const sinhP = Math.sinh(rho);
    const d = rho - this.camera.rho;
    const x = Math.sinh(d) - 2 * sinhP * this.coshC * s2;
    const y = sinhP * Math.sin(phi);
    const t = Math.cosh(d) + 2 * sinhP * this.sinhC * s2;
    const k = this.R / (1 + t);
    const u = x * k;
    const v = y * k;
    return [this.cx + u * this.cosT - v * this.sinT, this.cy + u * this.sinT + v * this.cosT];
  }

  /** Screen points along the arc at radius rho from theta0 to theta1, ends included. */
  arc(rho: number, theta0: number, theta1: number, out: number[]): void {
    this.curve((a) => this.screen(rho, a), theta0, theta1, true, out);
  }

  /** Screen points along the radial line at theta from rho0 to rho1, ends excluded. */
  radial(theta: number, rho0: number, rho1: number, out: number[]): void {
    this.curve((r) => this.screen(r, theta), rho0, rho1, false, out);
  }

  private curve(f: (s: number) => [number, number], a: number, b: number, ends: boolean, out: number[]): void {
    const start = f(a);
    if (ends) out.push(start[0], start[1]);
    // A few fixed pieces first: a full ring starts and ends at the same
    // point, where the chord test alone would see nothing to do.
    const pieces = 4;
    let prev = start;
    for (let i = 1; i <= pieces; i++) {
      const s = a + ((b - a) * i) / pieces;
      const next = f(s);
      this.subdivide(f, a + ((b - a) * (i - 1)) / pieces, s, prev, next, 0, out);
      if (i < pieces || ends) out.push(next[0], next[1]);
      prev = next;
    }
  }

  private subdivide(
    f: (s: number) => [number, number],
    a: number,
    b: number,
    pa: [number, number],
    pb: [number, number],
    depth: number,
    out: number[],
  ): void {
    if (depth >= MAX_DEPTH) return;
    const m = (a + b) / 2;
    const pm = f(m);
    const cx = pb[0] - pa[0];
    const cy = pb[1] - pa[1];
    const len2 = cx * cx + cy * cy;
    const mx = pm[0] - pa[0];
    const my = pm[1] - pa[1];
    // How far the midpoint is from the chord, and where along it it falls.
    // Near the camera the parameter is very uneven on screen, so a midpoint
    // close to the chord but near one end says little about the middle.
    const along = len2 > 0 ? (mx * cx + my * cy) / len2 : 0.5;
    const off2 = len2 > 0 ? (mx * cy - my * cx) ** 2 / len2 : mx * mx + my * my;
    const central = along > 0.25 && along < 0.75;
    if (off2 <= TOLERANCE_PX * TOLERANCE_PX && (central || len2 < 1)) return;
    this.subdivide(f, a, m, pa, pm, depth + 1, out);
    out.push(pm[0], pm[1]);
    this.subdivide(f, m, b, pm, pb, depth + 1, out);
  }
}
