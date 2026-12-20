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
/** Nodes smaller than this on screen don't get a label. */
const LABEL_PX = 5;
const LABEL_MAX_WIDTH = 220;
const FONT = "system-ui, sans-serif";

export interface Drawn {
  node: TreeNode;
  /** Maps the node's frame into the disk. */
  toView: Mobius;
  /** Screen position and radius in CSS pixels. */
  x: number;
  y: number;
  r: number;
}

export interface FrameStats {
  ms: number;
  nodes: number;
}

interface Rect {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export class Renderer {
  private ctx: CanvasRenderingContext2D;
  private width = 0;
  private height = 0;
  private cx = 0;
  private cy = 0;
  private R = 1;
  private labelCache = new Map<string, string>();
  drawn: Drawn[] = [];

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
    this.cx = this.width / 2;
    this.cy = this.height / 2;
    this.R = Math.min(this.width, this.height) / 2 - 16;
  }

  /** Screen point to disk point; may lie outside the disk. */
  toDisk(x: number, y: number): C {
    return { x: (x - this.cx) / this.R, y: (y - this.cy) / this.R };
  }

  /**
   * Draws the tree with `anchor` mapped into the disk by `view`. The anchor
   * is only the frame everything is computed from; `selected` is the node
   * the user chose, which gets the emphasis.
   */
  draw(
    anchor: TreeNode,
    view: Mobius,
    selected: TreeNode,
    hovered?: TreeNode,
    marked?: TreeNode,
  ): FrameStats {
    const start = performance.now();
    const { ctx, cx, cy, R } = this;
    const toScreen = (p: C) => ({ x: cx + p.x * R, y: cy + p.y * R });

    ctx.clearRect(0, 0, this.width, this.height);
    ctx.fillStyle = "#f4f2ee";
    ctx.beginPath();
    ctx.arc(cx, cy, R, 0, 2 * Math.PI);
    ctx.fill();

    const nodes: { node: TreeNode; toView: Mobius; center: C; r: number }[] = [];
    ctx.strokeStyle = "rgba(40, 40, 50, 0.2)";
    ctx.lineWidth = 1;
    ctx.beginPath();

    const edge = (p: C, q: C) => {
      const g = geodesic(p, q);
      const a = toScreen(p);
      ctx.moveTo(a.x, a.y);
      if (g.kind === "line") {
        const b = toScreen(q);
        ctx.lineTo(b.x, b.y);
      } else {
        const c = toScreen(g.center);
        ctx.arc(c.x, c.y, g.r * R, g.from, g.to, g.ccw);
      }
    };

    // Near p, one hyperbolic unit is (1 − |p|²) / 2 disk units long.
    const pxPerUnit = (p: C) => ((1 - abs2(p)) / 2) * R;

    const visitChild = (p: C, child: TreeNode, toView: Mobius) => {
      const childToView = compose(toView, child.toParent!);
      const q = positionOf(childToView);
      if (child.span! * SINH_STEP * pxPerUnit(q) < CULL_PX) return;
      edge(p, q);
      visit(child, childToView);
    };

    const visit = (node: TreeNode, toView: Mobius, skip?: TreeNode) => {
      const p = positionOf(toView);
      placeChildren(node);
      const bound = SINH_STEP * pxPerUnit(p) * MAX_GROWTH;
      for (const child of node.shown!) {
        // Largest first, so once one is too small the rest are too.
        if (child.span! * bound < CULL_PX) break;
        if (child !== skip) visitChild(p, child, toView);
      }
      if (node.rest) visitChild(p, node.rest, toView);
      const share = node.parent && node.parent.s > 0 ? node.s / node.parent.s : 1;
      let rho = 0.05 + 0.3 * Math.sqrt(share);
      // No wider than its slot, so siblings don't overlap: neighbours are
      // span · sinh(STEP) apart, measured where the children sit.
      if (node.span !== undefined) rho = Math.min(rho, 0.45 * node.span * SINH_STEP);
      // A small folder that's been chosen shouldn't look minor next to its
      // own contents.
      if (node === selected) rho = Math.max(rho, 0.3);
      const circle = hyperbolicCircle(p, rho);
      nodes.push({ node, toView, center: circle.center, r: circle.r });
    };

    visit(anchor, view);
    let child = anchor;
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

    this.drawn = [];
    for (const n of nodes) {
      const s = toScreen(n.center);
      const r = Math.max(n.r * R, 0.5);
      ctx.beginPath();
      ctx.arc(s.x, s.y, r, 0, 2 * Math.PI);
      ctx.fillStyle = colorOf(n.node);
      ctx.fill();
      if (n.node === hovered || n.node === marked) {
        ctx.lineWidth = 2;
        ctx.strokeStyle = "#1d1d24";
        ctx.stroke();
      }
      this.drawn.push({ node: n.node, toView: n.toView, x: s.x, y: s.y, r });
    }

    this.drawLabels(selected);
    return { ms: performance.now() - start, nodes: nodes.length };
  }

  private drawLabels(focus: TreeNode): void {
    // Here `focus` is the selected node.
    const { ctx, cx } = this;
    ctx.textBaseline = "middle";
    const placed: Rect[] = [];

    const focusDrawn = this.drawn.find((d) => d.node === focus);
    if (focusDrawn) {
      const { x, y, r } = focusDrawn;
      const size = Math.min(16, Math.max(11, r / 4));
      ctx.textAlign = "center";
      ctx.fillStyle = "#ffffff";
      const nameFont = `600 ${size}px ${FONT}`;
      const name = this.fit(focus.n, 2 * r - 8, nameFont);
      ctx.font = nameFont;
      ctx.fillText(name, x, y - size * 0.6);
      ctx.font = `400 ${Math.round(size * 0.85)}px ${FONT}`;
      ctx.fillText(formatBytes(focus.s), x, y + size * 0.7);
      placed.push({ x0: x - r, y0: y - r, x1: x + r, y1: y + r });
    }

    const candidates = this.drawn
      .filter((d) => d.node !== focus && d.r >= LABEL_PX)
      .sort((a, b) => b.r - a.r);
    ctx.textAlign = "left";
    for (const d of candidates) {
      const size = Math.round(Math.min(14, 10 + d.r / 8));
      const font = `${d.node.parent === focus ? 500 : 400} ${size}px ${FONT}`;
      const name = d.node.k === "g" ? `+${d.node.n}` : d.node.n;
      const text = this.fit(name, LABEL_MAX_WIDTH, font);
      ctx.font = font;
      const w = ctx.measureText(text).width;
      // Labels point away from the center, so they run outward.
      const x0 = d.x >= cx ? d.x + d.r + 4 : d.x - d.r - 4 - w;
      const rect = { x0: x0 - 2, y0: d.y - size / 2 - 1, x1: x0 + w + 2, y1: d.y + size / 2 + 1 };
      if (placed.some((p) => overlaps(p, rect))) continue;
      placed.push(rect);
      ctx.fillStyle = d.node.k === "g" ? "#6b6b75" : "#1d1d24";
      ctx.fillText(text, x0, d.y);
    }
  }

  /** Shortens text with an ellipsis to fit a width. */
  private fit(text: string, maxWidth: number, font: string): string {
    const key = `${font}|${Math.round(maxWidth)}|${text}`;
    const cached = this.labelCache.get(key);
    if (cached !== undefined) return cached;
    const ctx = this.ctx;
    ctx.font = font;
    let fitted = text;
    if (ctx.measureText(text).width > maxWidth) {
      let lo = 0;
      let hi = text.length;
      while (lo < hi) {
        const mid = Math.ceil((lo + hi) / 2);
        if (ctx.measureText(text.slice(0, mid) + "…").width <= maxWidth) lo = mid;
        else hi = mid - 1;
      }
      fitted = text.slice(0, lo) + "…";
    }
    if (this.labelCache.size > 20_000) this.labelCache.clear();
    this.labelCache.set(key, fitted);
    return fitted;
  }

  /** The smallest drawn node under a screen point. */
  hitTest(x: number, y: number): Drawn | undefined {
    let best: Drawn | undefined;
    for (const d of this.drawn) {
      const slop = Math.max(d.r, 4);
      if ((d.x - x) ** 2 + (d.y - y) ** 2 > slop * slop) continue;
      if (!best || d.r < best.r) best = d;
    }
    return best;
  }

  /** The drawn node closest to the center of the disk, ignoring groups. */
  nearestToCenter(): Drawn | undefined {
    let best: Drawn | undefined;
    let bestDist = Infinity;
    for (const d of this.drawn) {
      if (d.node.k === "g") continue;
      const dist = (d.x - this.cx) ** 2 + (d.y - this.cy) ** 2;
      if (dist < bestDist) {
        best = d;
        bestDist = dist;
      }
    }
    return best;
  }
}

const overlaps = (a: Rect, b: Rect) =>
  a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;

function colorOf(node: TreeNode): string {
  switch (node.k) {
    case "d":
      return node.x ? "#9aa3ad" : "#4a6fa5";
    case "f":
      return "#c98b2b";
    case "g":
      return "#cfc9bd";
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
