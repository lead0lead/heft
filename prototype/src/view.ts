// How the focused node sits in the disk: moved to `p` and turned by `turn`.
// Every disk map can be written as a translation after a rotation, and
// keeping the two apart makes them easy to animate and to correct
// separately: the rotation is what keeps the parent pointing up.

import {
  type C,
  type Mobius,
  abs2,
  apply,
  arg,
  compose,
  inverse,
  rotation,
  scale,
  translation,
} from "./geom";
import type { TreeNode } from "./layout";

export interface View {
  p: C;
  turn: number;
}

export const CENTERED: View = { p: { x: 0, y: 0 }, turn: 0 };

export function toMobius(view: View): Mobius {
  return compose(translation(view.p), rotation(view.turn));
}

export function fromMobius(m: Mobius): View {
  const p = apply(m, { x: 0, y: 0 });
  // What's left after undoing the translation is a pure rotation by 2·arg(a).
  const rest = compose(translation(scale(p, -1)), m);
  return { p, turn: 2 * arg(rest.a) };
}

/** The turn that puts `node`'s parent straight above it on screen. */
export function parentUpTurn(node: TreeNode): number {
  if (!node.parent) return 0;
  // Translations from the origin don't change directions there, so turning
  // the focus's own frame is enough.
  const parent = apply(inverse(node.toParent!), { x: 0, y: 0 });
  return -Math.PI / 2 - arg(parent);
}

/** Moves the disk so `from` ends up at `to`, sliding along the geodesic through both. */
export function slide(from: C, to: C): Mobius {
  const toOrigin = translation(scale(from, -1));
  return compose(inverse(toOrigin), compose(translation(apply(toOrigin, to)), toOrigin));
}

/** The view a fraction t of the way from a to b, moving along a geodesic. */
export function between(a: View, b: View, t: number): View {
  const toOrigin = translation(scale(a.p, -1));
  const d = apply(toOrigin, b.p);
  const len = Math.sqrt(abs2(d));
  let p = a.p;
  if (len > 1e-12) {
    const r = Math.tanh(t * Math.atanh(len));
    p = apply(inverse(toOrigin), scale(d, r / len));
  }
  return { p, turn: a.turn + t * shortestTurn(a.turn, b.turn) };
}

export function shortestTurn(from: number, to: number): number {
  const d = (((to - from) % (2 * Math.PI)) + 3 * Math.PI) % (2 * Math.PI);
  return d - Math.PI;
}

/** Hyperbolic distance a view travels between a and b, for timing. */
export function travel(a: View, b: View): number {
  const d = apply(translation(scale(a.p, -1)), b.p);
  return 2 * Math.atanh(Math.min(Math.sqrt(abs2(d)), 1 - 1e-12));
}
