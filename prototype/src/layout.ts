// The tree as a map in the hyperbolic plane. The map is a sunburst in hyperbolic polar coordinates around the root:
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
  /** Directory, file, symlink, other. */
  k: "d" | "f" | "l" | "o";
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
  /** Children with parent links set, largest first. */
  kids?: TreeNode[];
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

export interface DiskInfo {
  name: string;
  mount: string;
  fs: string;
  total: number;
  used: number;
}

export interface ScanDocument {
  version: number;
  root: string;
  scanned_at: number;
  disks?: DiskInfo[];
  tree: TreeNode;
}

export function kidsOf(node: TreeNode): TreeNode[] {
  if (node.kids) return node.kids;
  const kids = node.c ?? [];
  for (const kid of kids) kid.parent = node;
  node.kids = kids;
  return kids;
}

/** Forgets the layout below `node`, after a layout setting changed. */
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


const filesIn = (n: TreeNode) => (n.k === "d" ? (n.f ?? 0) : 1);
const bySize = (a: TreeNode, b: TreeNode) => b.s - a.s || (a.n < b.n ? -1 : a.n > b.n ? 1 : 0);

/** Adds a change in size and file count to every folder above `node`, keeping each one's children in size order. */
function propagate(node: TreeNode, ds: number, da: number, df: number): void {
  for (let n = node.parent; n; n = n.parent) {
    n.s += ds;
    n.a += da;
    if (n.k === "d") n.f = (n.f ?? 0) + df;
    n.c?.sort(bySize);
  }
}

/** Gives `node` the contents of a fresh scan of the same folder, after a rescan. */
export function replaceContents(node: TreeNode, fresh: TreeNode): void {
  propagate(node, fresh.s - node.s, fresh.a - node.a, filesIn(fresh) - filesIn(node));
  node.s = fresh.s;
  node.a = fresh.a;
  node.f = fresh.f;
  node.m = fresh.m;
  node.u = fresh.u;
  node.x = fresh.x;
  node.c = fresh.c;
}

/** Takes `node` out of the tree (it was moved to the trash). */
export function removeNode(node: TreeNode): void {
  const parent = node.parent!;
  propagate(node, -node.s, -node.a, -filesIn(node));
  parent.c = parent.c!.filter((c) => c !== node);
}

/** Puts a removed node back under its parent (the trash was undone). */
export function restoreNode(node: TreeNode): void {
  const parent = node.parent!;
  parent.c = [...(parent.c ?? []), node].sort(bySize);
  propagate(node, node.s, node.a, filesIn(node));
}

/** Follows a list of names down from `root`, as far as they still exist. */
export function findByNames(root: TreeNode, names: string[]): TreeNode {
  let node = root;
  for (const name of names) {
    const next = node.c?.find((c) => c.n === name);
    if (!next) break;
    node = next;
  }
  return node;
}
