// Size-weighted wedge layout of the tree in the hyperbolic plane, after
// Lamping and Rao's hyperbolic browser (1995).
//
// Every node has its own frame, with itself at the origin. In that frame it
// owns a wedge of directions; its children split the wedge by size and sit
// at a fixed hyperbolic distance along the middle of their share. A child's
// wedge in its own frame is its share of the parent's wedge carried over by
// the translation, so its edges still end at the same ideal points on the
// circle. Hyperbolic wedges are convex, so subtrees never overlap.
//
// Positions are only ever relative to a parent, never global, so precision
// doesn't run out deep in the tree. Children are laid out the first time
// they are needed.

import { type C, type Mobius, IDENTITY, apply, arg, inverse, polar, radiusAt, translation } from "./geom";

export interface ScanNode {
  n: string;
  /** Directory, file, symlink, other; "g" is a group made by the layout. */
  k: "d" | "f" | "l" | "o" | "g";
  s: number;
  a: number;
  f?: number;
  m: number;
  u?: 1;
  x?: 1;
  c?: TreeNode[];
}

export interface TreeNode extends ScanNode {
  parent?: TreeNode;
  /** Maps this node's frame into its parent's. */
  toParent?: Mobius;
  /** Width of this node's share of its parent's wedge, in the parent's frame. */
  span?: number;
  /** Wedge in this node's own frame, lo < hi ≤ lo + 2π. */
  lo?: number;
  hi?: number;
  childrenPlaced?: boolean;
  /** Children drawn as nodes of their own, largest first. */
  shown?: TreeNode[];
  /** The children too small to draw separately, drawn as one group node. */
  rest?: TreeNode;
  /** For a group: the children it stands for. */
  members?: TreeNode[];
}

export interface ScanDocument {
  version: number;
  root: string;
  scanned_at: number;
  tree: TreeNode;
}

/** Hyperbolic distance from a node to each of its children. */
export const STEP = 1.1;

/**
 * Children whose share of the wedge is narrower than this (radians, in the
 * parent's frame) are grouped, so they don't pile up on one spot. With the
 * parent in the center that's about 16 px apart on a 1000 px disk.
 */
export const MIN_SPAN = 0.05;

const TAU = 2 * Math.PI;

export function placeRoot(root: TreeNode): void {
  root.toParent = IDENTITY;
  root.lo = -Math.PI / 2;
  root.hi = root.lo + TAU;
}

export function placeChildren(node: TreeNode): void {
  if (node.childrenPlaced) return;
  node.childrenPlaced = true;
  node.shown = [];
  const children = node.c;
  if (!children || children.length === 0) return;
  const lo = node.lo!;
  const span = node.hi! - lo;

  const total = children.reduce((sum, c) => sum + c.s, 0);
  const shareOf = (c: TreeNode) => (total > 0 ? c.s / total : 1 / children.length);
  // Children arrive sorted largest first, so the small ones are a tail.
  let cut = children.findIndex((c) => shareOf(c) * span < MIN_SPAN);
  if (cut === -1 || children.length - cut < 2) cut = children.length;
  const placed = children.slice(0, cut);
  if (cut < children.length) {
    node.rest = group(children.slice(cut));
    placed.push(node.rest);
  }

  const r = radiusAt(STEP);
  // A translation by r stretches angles by at most this factor.
  const maxStretch = (1 + r) / (1 - r);
  let start = lo;
  for (const child of placed) {
    const end = start + span * (child === node.rest ? 1 - (start - lo) / span : shareOf(child));
    const theta = (start + end) / 2;

    child.parent = node;
    child.span = end - start;
    child.toParent = translation(polar(r, theta));
    const fromParent = inverse(child.toParent);
    const a = arg(apply(fromParent, polar(1, start)));
    let width = arg(apply(fromParent, polar(1, end))) - a;
    width = ((width % TAU) + TAU) % TAU;
    if (end - start >= TAU - 1e-12) {
      width = TAU;
    } else if (width > (end - start) * maxStretch + 1e-9) {
      // Rounding made a tiny wedge wrap around to almost a full circle.
      width = 0;
    }
    child.lo = a;
    child.hi = a + width;
    if (child !== node.rest) node.shown.push(child);
    start = end;
  }
}

function group(members: TreeNode[]): TreeNode {
  let s = 0;
  let a = 0;
  let f = 0;
  let m = 0;
  for (const c of members) {
    s += c.s;
    a += c.a;
    f += c.k === "d" ? (c.f ?? 0) : 1;
    m = Math.max(m, c.m);
  }
  return { n: `${members.length.toLocaleString("en")} small items`, k: "g", s, a, f, m, members };
}

/** Where a node's frame origin lands under a transform. */
export const positionOf = (toView: Mobius): C => apply(toView, { x: 0, y: 0 });

export function pathTo(node: TreeNode): TreeNode[] {
  const path: TreeNode[] = [];
  for (let n: TreeNode | undefined = node; n; n = n.parent) path.push(n);
  return path.reverse();
}
