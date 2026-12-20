import {
  type C,
  type Mobius,
  abs2,
  compose,
  geodesic,
  hyperbolicCircle,
  inverse,
} from "./geom";
import { STEP, type TreeNode, placeChildren, positionOf } from "./layout";

/**
 * A child is skipped, with everything below it, when its share of the
 * wedge is narrower than this on screen: it would only pile up on its
 * siblings.
 */
const CULL_PX = 1.5;
const SINH_STEP = Math.sinh(STEP);
// The disk's scale changes by at most a factor e^d over a distance d, so no
// child can be drawn larger than this many times its parent's scale.
const MAX_GROWTH = Math.exp(STEP);
/** Nodes at least this large on screen get a label. */
const LABEL_PX = 9;

export interface Hit {
  node: TreeNode;
  x: number;
  y: number;
  r: number;
}

export interface FrameStats {
  ms: number;
  nodes: number;
}

interface Drawn {
  node: TreeNode;
  center: C;
  r: number;
}

export class Renderer {
  private ctx: CanvasRenderingContext2D;
  private width = 0;
  private height = 0;
  hits: Hit[] = [];

  constructor(private canvas: HTMLCanvasElement) {
    this.ctx = canvas.getContext("2d")!;
  }

  resize(): void {
    const dpr = window.devicePixelRatio || 1;
    this.width = this.canvas.clientWidth;
    this.height = this.canvas.clientHeight;
    this.canvas.width = Math.round(this.width * dpr);
    this.canvas.height = Math.round(this.height * dpr);
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  /** Draws the tree with `focus` mapped into the disk by `view`. */
  draw(focus: TreeNode, view: Mobius): FrameStats {
    const start = performance.now();
    const ctx = this.ctx;
    const cx = this.width / 2;
    const cy = this.height / 2;
    const R = Math.min(this.width, this.height) / 2 - 16;
    const toScreen = (p: C) => ({ x: cx + p.x * R, y: cy + p.y * R });

    ctx.clearRect(0, 0, this.width, this.height);
    ctx.fillStyle = "#f4f2ee";
    ctx.beginPath();
    ctx.arc(cx, cy, R, 0, 2 * Math.PI);
    ctx.fill();

    const drawn: Drawn[] = [];
    ctx.strokeStyle = "rgba(40, 40, 50, 0.22)";
    ctx.lineWidth = 1;
    ctx.beginPath();

    const edge = (p: C, q: C) => {
      const g = geodesic(p, q);
      const a = toScreen(p);
      if (g.kind === "line") {
        const b = toScreen(q);
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
      } else {
        const c = toScreen(g.center);
        ctx.moveTo(a.x, a.y);
        ctx.arc(c.x, c.y, g.r * R, g.from, g.to, g.ccw);
      }
    };

    // Near p, one hyperbolic unit is (1 − |p|²) / 2 disk units long.
    const pxPerUnit = (p: C) => ((1 - abs2(p)) / 2) * R;

    const visit = (node: TreeNode, toView: Mobius, skip?: TreeNode) => {
      const p = positionOf(toView);
      const bound = SINH_STEP * pxPerUnit(p) * MAX_GROWTH;
      placeChildren(node);
      for (const child of node.c ?? []) {
        // Children are sorted largest first, so the rest are all too small.
        if (child.span! * bound < CULL_PX) break;
        if (child === skip) continue;
        const childToView = compose(toView, child.toParent!);
        const q = positionOf(childToView);
        if (child.span! * SINH_STEP * pxPerUnit(q) < CULL_PX) continue;
        edge(p, q);
        visit(child, childToView);
      }
      const share = node.parent && node.parent.s > 0 ? node.s / node.parent.s : 1;
      const circle = hyperbolicCircle(p, 0.05 + 0.3 * Math.sqrt(share));
      drawn.push({ node, center: circle.center, r: circle.r });
    };

    visit(focus, view);
    let child = focus;
    let childToView = view;
    while (child.parent) {
      const parent = child.parent;
      const parentToView = compose(childToView, inverse(child.toParent!));
      const p = positionOf(parentToView);
      if (pxPerUnit(p) * STEP < CULL_PX) break;
      edge(p, positionOf(childToView));
      visit(parent, parentToView, child);
      child = parent;
      childToView = parentToView;
    }
    ctx.stroke();

    this.hits = [];
    for (const d of drawn) {
      const s = toScreen(d.center);
      const r = d.r * R;
      ctx.fillStyle = colorOf(d.node);
      ctx.beginPath();
      ctx.arc(s.x, s.y, Math.max(r, 0.5), 0, 2 * Math.PI);
      ctx.fill();
      this.hits.push({ node: d.node, x: s.x, y: s.y, r });
    }

    ctx.fillStyle = "#1d1d24";
    ctx.textBaseline = "middle";
    for (const hit of this.hits) {
      if (hit.r < LABEL_PX) continue;
      const size = Math.min(15, 9 + hit.r / 6);
      ctx.font = `${hit.node === focus ? 600 : 400} ${size}px system-ui, sans-serif`;
      ctx.fillText(hit.node.n, hit.x + hit.r + 4, hit.y);
    }

    return { ms: performance.now() - start, nodes: drawn.length };
  }

  /** The smallest drawn node under a screen point. */
  hitTest(x: number, y: number): TreeNode | undefined {
    let best: Hit | undefined;
    for (const hit of this.hits) {
      const slop = Math.max(hit.r, 4);
      if ((hit.x - x) ** 2 + (hit.y - y) ** 2 > slop * slop) continue;
      if (!best || hit.r < best.r) best = hit;
    }
    return best?.node;
  }
}

function colorOf(node: TreeNode): string {
  switch (node.k) {
    case "d":
      return node.x ? "#9aa3ad" : "#4a6fa5";
    case "f":
      return "#c98b2b";
    default:
      return "#8c8c8c";
  }
}

export function formatBytes(n: number): string {
  const units = ["B", "kB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1000 && i < units.length - 1) {
    n /= 1000;
    i++;
  }
  return `${n < 10 && i > 0 ? n.toFixed(1) : Math.round(n)} ${units[i]}`;
}
