// The tree as a map in the hyperbolic plane. Each folder shows its larger
// children as cells of their own; the rest are collected into a "small
// items" group that behaves like a folder. Grouping depends only on a node
// and its children, so the map never changes while you move around.
//
// The map is a sunburst in hyperbolic polar coordinates around the root:
// a cell's angle is its share of its parent's angle, and its children start
// where it ends. Unlike a flat sunburst, a cell doesn't end at a fixed
// radius: it reaches outward until it's at least cellWidth across. Room
// grows exponentially with radius, so a 1% folder needs only about
// ln 100 ≈ 4.6 units more than its parent to be as wide, and everything,
// however small, gets a readable cell somewhere further out.

import type { Polar } from "./hyper";
import { tuning } from "./tuning";

export interface ScanNode {
  n: string;
  /** Directory, file, symlink, other; "g" is a group made here. */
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
  /** What the sunburst shows inside this node, largest first. */
  kids?: TreeNode[];
  /** For a group: the items it stands for, largest first. */
  members?: TreeNode[];
  /** Cached kidRanges. */
  ranges?: [number, number][];
  /** The cell: angles θ0..θ1 and radii ρ0..ρ1 around the root. */
  t0?: number;
  t1?: number;
  r0?: number;
  r1?: number;
  /** Whether the kids' cells have been worked out. */
  placed?: boolean;
}

export interface ScanDocument {
  version: number;
  root: string;
  scanned_at: number;
  tree: TreeNode;
}

export function kidsOf(node: TreeNode): TreeNode[] {
  if (node.kids) return node.kids;
  const items = node.k === "g" ? node.members! : (node.c ?? []);
  const total = items.reduce((sum, c) => sum + c.s, 0);
  // Items arrive sorted largest first, so the small ones are a tail.
  // Empty items (a share of 0, or anything in an empty folder) count as small.
  let cut = items.findIndex((c) => total === 0 || c.s / total < tuning.minShare);
  if (cut === -1) cut = items.length;

  let kids: TreeNode[];
  if (items.length - cut < 2) {
    kids = items.slice();
  } else if (cut > 0) {
    const rest = items.slice(cut);
    kids = [...items.slice(0, cut), group(`${rest.length.toLocaleString("en")} small items`, rest)];
  } else {
    kids = chunk(items);
  }
  for (const kid of kids) kid.parent = node;
  node.kids = kids;
  return kids;
}

/**
 * When nothing in a group is large enough to show on its own (thousands of
 * similar cache files, say), splits it by rank into chunks that each are,
 * so opening it always makes progress.
 */
function chunk(items: TreeNode[]): TreeNode[] {
  const most = Math.max(2, Math.floor(1 / (2 * tuning.minShare)));
  if (items.length <= most) return items.slice();
  const size = Math.ceil(items.length / most);
  const chunks: TreeNode[] = [];
  for (let i = 0; i < items.length; i += size) {
    const part = items.slice(i, i + size);
    const name = `Items ${(i + 1).toLocaleString("en")}–${(i + part.length).toLocaleString("en")}`;
    chunks.push(group(name, part));
  }
  return chunks;
}

function group(name: string, members: TreeNode[]): TreeNode {
  let s = 0;
  let a = 0;
  let f = 0;
  let m = 0;
  for (const c of members) {
    s += c.s;
    a += c.a;
    f += c.k === "d" || c.k === "g" ? (c.f ?? 0) : 1;
    m = Math.max(m, c.m);
  }
  return { n: name, k: "g", s, a, f, m, members };
}

/** Forgets grouping below `node`, after the grouping threshold changed. */
export function clearLayout(node: TreeNode): void {
  if (node.kids) {
    for (const kid of node.kids) clearLayout(kid);
    for (const c of node.c ?? []) clearLayout(c);
  }
  node.kids = undefined;
  node.ranges = undefined;
  node.placed = false;
}

const TAU = 2 * Math.PI;

export function placeRoot(root: TreeNode): void {
  root.t0 = -Math.PI / 2;
  root.t1 = root.t0 + TAU;
  root.r0 = 0;
  root.r1 = tuning.rootRadius;
}

/** Works out the cells of a node's kids, once. */
export function placeKids(node: TreeNode): void {
  if (node.placed) return;
  node.placed = true;
  const kids = kidsOf(node);
  const ranges = kidRanges(node);
  const span = node.t1! - node.t0!;
  for (let i = 0; i < kids.length; i++) {
    const kid = kids[i]!;
    const [a, b] = ranges[i]!;
    kid.t0 = node.t0! + a * span;
    kid.t1 = node.t0! + b * span;
    kid.r0 = node.r1!;
    const width = kid.t1 - kid.t0;
    // Out to where an arc of this angle is cellWidth long: θ·sinh(ρ) = w.
    const wide = width > 0 ? Math.asinh(tuning.cellWidth / width) : 0;
    kid.r1 = Math.min(kid.r0 + tuning.maxDepth, Math.max(kid.r0 + tuning.minDepth, wide));
  }
}

/** The deepest cell whose wedge contains a world point at or beyond its start. */
export function locate(root: TreeNode, p: Polar): TreeNode {
  let node = root;
  const theta = node.t0! + ((((p.theta - node.t0!) % TAU) + TAU) % TAU);
  for (;;) {
    placeKids(node);
    const kids = kidsOf(node);
    // Kids' angles increase, so binary search for the one containing theta.
    let lo = 0;
    let hi = kids.length - 1;
    let found: TreeNode | undefined;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      const k = kids[mid]!;
      if (theta < k.t0!) hi = mid - 1;
      else if (theta >= k.t1!) lo = mid + 1;
      else {
        found = k;
        break;
      }
    }
    if (!found || p.rho < found.r0!) return node;
    node = found;
  }
}

/** Where the camera goes to look at a cell: near its outer end, where it's widest. */
export function anchorOf(node: TreeNode): Polar {
  if (!node.parent) return { rho: 0, theta: 0 };
  const depth = node.r1! - node.r0!;
  return { rho: node.r1! - Math.min(0.7, depth / 2), theta: (node.t0! + node.t1!) / 2 };
}

export function pathTo(node: TreeNode): TreeNode[] {
  const path: TreeNode[] = [];
  for (let n: TreeNode | undefined = node; n; n = n.parent) path.push(n);
  return path.reverse();
}

export function isAncestor(a: TreeNode, b: TreeNode): boolean {
  for (let n: TreeNode | undefined = b; n; n = n.parent) if (n === a) return true;
  return false;
}

/** Each kid's share of the circle, as [start, end) fractions of its parent. */
export function kidRanges(node: TreeNode): [number, number][] {
  if (node.ranges) return node.ranges;
  const kids = kidsOf(node);
  const total = kids.reduce((sum, k) => sum + k.s, 0);
  const ranges: [number, number][] = [];
  let start = 0;
  for (const kid of kids) {
    const end = total > 0 ? start + kid.s / total : start + 1 / kids.length;
    ranges.push([start, end]);
    start = end;
  }
  node.ranges = ranges;
  return ranges;
}

/** Where `node` sits inside `ref`: its range as fractions of ref, and how many levels down. */
export function placeWithin(ref: TreeNode, node: TreeNode): { u0: number; u1: number; depth: number } {
  const path = pathTo(node);
  let i = path.indexOf(ref);
  if (i === -1) throw new Error("node is not inside ref");
  let u0 = 0;
  let u1 = 1;
  let depth = 0;
  for (; i < path.length - 1; i++) {
    const parent = path[i]!;
    const child = path[i + 1]!;
    const [a, b] = kidRanges(parent)[kidsOf(parent).indexOf(child)]!;
    const w = u1 - u0;
    [u0, u1] = [u0 + a * w, u0 + b * w];
    depth++;
  }
  return { u0, u1, depth };
}
