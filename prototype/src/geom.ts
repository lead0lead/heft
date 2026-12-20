// Poincaré disk geometry. Points are complex numbers inside the unit disk;
// the isometries are the Möbius maps z ↦ (az + b) / (b̄z + ā) with
// |a|² − |b|² = 1, which compose like the 2×2 matrices [[a, b], [b̄, ā]].

export interface C {
  x: number;
  y: number;
}

export const ZERO: C = { x: 0, y: 0 };

export const add = (p: C, q: C): C => ({ x: p.x + q.x, y: p.y + q.y });
export const sub = (p: C, q: C): C => ({ x: p.x - q.x, y: p.y - q.y });
export const mul = (p: C, q: C): C => ({
  x: p.x * q.x - p.y * q.y,
  y: p.x * q.y + p.y * q.x,
});
export const conj = (p: C): C => ({ x: p.x, y: -p.y });
export const abs2 = (p: C): number => p.x * p.x + p.y * p.y;
export const scale = (p: C, k: number): C => ({ x: p.x * k, y: p.y * k });
export const polar = (r: number, theta: number): C => ({
  x: r * Math.cos(theta),
  y: r * Math.sin(theta),
});
export const arg = (p: C): number => Math.atan2(p.y, p.x);

export function div(p: C, q: C): C {
  const d = abs2(q);
  return { x: (p.x * q.x + p.y * q.y) / d, y: (p.y * q.x - p.x * q.y) / d };
}

export interface Mobius {
  a: C;
  b: C;
}

export const IDENTITY: Mobius = { a: { x: 1, y: 0 }, b: ZERO };

export function apply(m: Mobius, z: C): C {
  return div(add(mul(m.a, z), m.b), add(mul(conj(m.b), z), conj(m.a)));
}

/** m ∘ n: apply n first. */
export function compose(m: Mobius, n: Mobius): Mobius {
  return normalize({
    a: add(mul(m.a, n.a), mul(m.b, conj(n.b))),
    b: add(mul(m.a, n.b), mul(m.b, conj(n.a))),
  });
}

export function inverse(m: Mobius): Mobius {
  return { a: conj(m.a), b: scale(m.b, -1) };
}

/** Rescales so |a|² − |b|² = 1 again; rounding drifts it after many compositions. */
function normalize(m: Mobius): Mobius {
  const k = 1 / Math.sqrt(abs2(m.a) - abs2(m.b));
  return { a: scale(m.a, k), b: scale(m.b, k) };
}

/** The hyperbolic translation taking 0 to c, along the line through both. */
export function translation(c: C): Mobius {
  const k = 1 / Math.sqrt(1 - abs2(c));
  return { a: { x: k, y: 0 }, b: scale(c, k) };
}

export function rotation(theta: number): Mobius {
  return { a: polar(1, theta / 2), b: ZERO };
}

/** Hyperbolic distance from the origin to a point at Euclidean radius r. */
export const distanceFromOrigin = (r: number): number => 2 * Math.atanh(r);

/** Euclidean radius of a point at hyperbolic distance d from the origin. */
export const radiusAt = (d: number): number => Math.tanh(d / 2);

/**
 * A hyperbolic circle of radius rho around p is a Euclidean circle too, but
 * with its center pulled toward the origin.
 */
export function hyperbolicCircle(p: C, rho: number): { center: C; r: number } {
  const s = Math.sqrt(abs2(p));
  const dir = s > 1e-12 ? scale(p, 1 / s) : { x: 1, y: 0 };
  const d = distanceFromOrigin(s);
  const near = radiusAt(d - rho);
  const far = radiusAt(d + rho);
  return { center: scale(dir, (near + far) / 2), r: (far - near) / 2 };
}

export type Geodesic =
  | { kind: "line" }
  | { kind: "arc"; center: C; r: number; from: number; to: number; ccw: boolean };

/**
 * The geodesic between p and q: an arc of the circle through p and q that
 * meets the unit circle at right angles, or a straight line if that circle
 * would pass (nearly) through the origin.
 */
export function geodesic(p: C, q: C): Geodesic {
  // The circle also passes through the inversion of p (or q) in the unit
  // circle; using the point farther from the origin keeps it finite.
  const far = abs2(p) > abs2(q) ? p : q;
  if (abs2(far) < 1e-12) return { kind: "line" };
  const inv = scale(far, 1 / abs2(far));
  const center = circumcenter(p, q, inv);
  if (!center) return { kind: "line" };
  const r = Math.sqrt(abs2(sub(p, center)));
  if (r > 1e4) return { kind: "line" };
  const from = arg(sub(p, center));
  const to = arg(sub(q, center));
  let delta = to - from;
  while (delta > Math.PI) delta -= 2 * Math.PI;
  while (delta < -Math.PI) delta += 2 * Math.PI;
  return { kind: "arc", center, r, from, to, ccw: delta < 0 };
}

function circumcenter(a: C, b: C, c: C): C | null {
  const d = 2 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
  if (Math.abs(d) < 1e-12) return null;
  const a2 = abs2(a);
  const b2 = abs2(b);
  const c2 = abs2(c);
  return {
    x: (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d,
    y: (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d,
  };
}

/** Hyperbolic distance between two points in the disk. */
export function distance(p: C, q: C): number {
  const num = 2 * abs2(sub(p, q));
  const den = (1 - abs2(p)) * (1 - abs2(q));
  return Math.acosh(1 + num / den);
}
