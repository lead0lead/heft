// Draws the map: every cell near enough to the camera, as a polygon sampled
// in world coordinates and projected into the Poincaré disk, so cells curve
// the way hyperbolic space does.

import { nodeColor, textOn } from "./colors";
import { formatBytes } from "./format";
import { type Disk, type Polar, Projector, project, scaleAt, unproject, visibleSpread, wedgeDistance } from "./hyper";
import { type TreeNode, kidsOf, locate, placeKids } from "./layout";
import { theme } from "./theme";
import { tuning } from "./tuning";


interface Cell {
  node: TreeNode;
  pts: number[];
  minx: number;
  miny: number;
  maxx: number;
  maxy: number;
}

export class MapView {
  private ctx: CanvasRenderingContext2D;
  private width = 0;
  private height = 0;
  cx = 0;
  cy = 0;
  R = 1;
  /** What the root is called on screen: the place ("Home", a disk), not the folder name. */
  rootName: string | undefined;
  private widths = new Map<string, number>();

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
    this.R = Math.max(10, Math.min(this.width, this.height) / 2 - 16);
  }

  toDisk(x: number, y: number): Disk {
    return { x: (x - this.cx) / this.R, y: (y - this.cy) / this.R };
  }

  /**
   * Draws the map. With `fade` below 1 it's drawn see-through over what's
   * already on the canvas (the disk picker, while switching between them).
   */
  draw(
    root: TreeNode,
    camera: Polar,
    current: TreeNode | undefined,
    hovered: TreeNode | undefined,
    fade = 1,
  ): number {
    const { ctx, cx, cy, R } = this;
    ctx.save();
    if (fade < 1) {
      ctx.globalAlpha = fade;
    } else {
      ctx.clearRect(0, 0, this.width, this.height);
      ctx.beginPath();
      ctx.arc(cx, cy, R, 0, 2 * Math.PI);
      ctx.fillStyle = theme.disk;
      ctx.fill();
    }

    // Beyond this distance a cell is under tuning.minCellPx: the disk's scale
    // falls off as about 2R·e^−d per unit, and cells are about cellWidth
    // across. The number of cells within reach grows as e^d, so this cutoff
    // decides most of the frame's cost.
    const cutoff = Math.log((2 * R * tuning.cellWidth) / tuning.minCellPx);
    const cells: Cell[] = [];
    const projector = new Projector(camera, cx, cy, R);

    const visit = (node: TreeNode) => {
      if (node.parent) {
        const region = wedgeDistance(camera, node.t0!, node.t1!, node.r0!);
        if (region > cutoff) return;
        // How wide the cell looks on screen, roughly: its width at the
        // radius nearest the camera, seen from that distance, or its
        // (widest) outer edge, seen from its own distance, whichever is more.
        // Pairing the outer width with the nearest distance would count a
        // folder of thousands of hair-thin spikes as thousands of cells.
        const own = wedgeDistance(camera, node.t0!, node.t1!, node.r0!, node.r1!);
        const angle = node.t1! - node.t0!;
        const nearRho = Math.min(node.r1!, Math.max(node.r0!, camera.rho));
        const outer = wedgeDistance(camera, node.t0!, node.t1!, node.r1!, node.r1!);
        const width = Math.max(
          angle * Math.sinh(nearRho) * Math.exp(-own),
          angle * Math.sinh(node.r1!) * Math.exp(-outer),
        );
        if (2 * R * width >= tuning.minCellPx) cells.push(this.polygon(node, projector));
      } else {
        cells.push(this.polygon(node, projector));
      }
      // All kids start at r1; if that's out of reach, so are they.
      if (node.r1! - camera.rho > cutoff) return;
      placeKids(node);
      const kids = kidsOf(node);
      // Nothing inside a wedge of angle Δθ ever looks wider than about
      // R·Δθ·e^ρc on screen (its width grows as sinh ρ while its distance
      // from the camera grows at least as fast as |ρ − ρc|). Kids come
      // largest first, so their angles shrink: stop at the first too thin.
      const thinnest = tuning.minCellPx / (R * Math.exp(camera.rho));
      const visible = (kid: TreeNode) => kid.t1! - kid.t0! >= thinnest;
      if (kids.length <= 32) {
        for (const kid of kids) {
          if (!visible(kid)) break;
          visit(kid);
        }
      } else {
        // A big folder (a cache, say, with thousands of files): only the
        // kids within reach in angle can be seen.
        const spread = visibleSpread(camera, node.r1!, cutoff);
        if (spread < 0) return;
        const TAU = 2 * Math.PI;
        const base = node.t0! + ((((camera.theta - node.t0!) % TAU) + TAU) % TAU);
        for (const shift of [-TAU, 0, TAU]) {
          const lo = Math.max(node.t0!, base + shift - spread);
          const hi = Math.min(node.t1!, base + shift + spread);
          if (lo >= hi) continue;
          for (let i = firstEndingAfter(kids, lo); i < kids.length && kids[i]!.t0! < hi; i++) {
            if (!visible(kids[i]!)) break;
            visit(kids[i]!);
          }
        }
      }
    };
    visit(root);

    // One fill per color and one stroke for all the gaps: separate calls
    // per cell would cost more than everything else in the frame.
    const byColor = new Map<string, Cell[]>();
    for (const cell of cells) {
      const color = nodeColor(cell.node);
      const list = byColor.get(color);
      if (list) list.push(cell);
      else byColor.set(color, [cell]);
    }
    for (const [color, list] of byColor) {
      ctx.beginPath();
      for (const cell of list) this.trace(cell.pts);
      ctx.fillStyle = color;
      ctx.fill();
    }
    ctx.beginPath();
    for (const cell of cells) if (cell.maxx - cell.minx > 4 && cell.maxy - cell.miny > 4) this.trace(cell.pts);
    ctx.lineWidth = 1;
    ctx.strokeStyle = theme.gap;
    ctx.stroke();

    for (const [node, width, color] of [
      [current, 1.5, theme.textMuted],
      [hovered, 2, theme.text],
    ] as const) {
      const cell = node && cells.find((c) => c.node === node);
      if (!cell) continue;
      ctx.beginPath();
      this.trace(cell.pts);
      ctx.lineWidth = width;
      ctx.strokeStyle = color;
      ctx.stroke();
    }

    for (const cell of cells) this.label(cell, camera);

    ctx.beginPath();
    ctx.arc(cx, cy, R, 0, 2 * Math.PI);
    ctx.lineWidth = 1;
    ctx.strokeStyle = theme.rim;
    ctx.stroke();
    // The reticle marks the point the breadcrumb describes.
    ctx.strokeStyle = theme.accent;
    ctx.beginPath();
    ctx.moveTo(cx - 6, cy);
    ctx.lineTo(cx + 6, cy);
    ctx.moveTo(cx, cy - 6);
    ctx.lineTo(cx, cy + 6);
    ctx.stroke();
    ctx.restore();
    return cells.length;
  }

  /**
   * Before there's a map: the root disc alone, where the map's root will
   * appear, with a message in it (scanning, or what went wrong).
   */
  drawMessage(title: string, detail: string): void {
    const { ctx, cx, cy, R } = this;
    ctx.clearRect(0, 0, this.width, this.height);
    ctx.beginPath();
    ctx.arc(cx, cy, R, 0, 2 * Math.PI);
    ctx.fillStyle = theme.disk;
    ctx.fill();
    ctx.strokeStyle = theme.rim;
    ctx.lineWidth = 1;
    ctx.stroke();
    const r = Math.tanh(tuning.rootRadius / 2) * R;
    ctx.beginPath();
    ctx.arc(cx, cy, r, 0, 2 * Math.PI);
    ctx.fillStyle = theme.root;
    ctx.fill();
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillStyle = theme.text;
    ctx.font = `600 16px ${theme.font}`;
    ctx.fillText(this.fit(title, 1.7 * r, ctx.font), cx, cy - 10);
    ctx.fillStyle = theme.textMuted;
    ctx.font = `400 12px ${theme.font}`;
    ctx.fillText(this.fit(detail, 1.7 * r, ctx.font), cx, cy + 12);
  }

  /** A cell's outline as screen points, sampled densely enough to look smooth. */
  private polygon(node: TreeNode, projector: Projector): Cell {
    const pts: number[] = [];
    const { t0, t1, r0, r1 } = node as Required<TreeNode>;
    if (!node.parent) {
      projector.arc(r1, t0, t1, pts);
    } else {
      projector.arc(r1, t0, t1, pts);
      projector.radial(t1, r1, r0, pts);
      projector.arc(r0, t1, t0, pts);
      projector.radial(t0, r0, r1, pts);
    }
    let minx = Infinity;
    let miny = Infinity;
    let maxx = -Infinity;
    let maxy = -Infinity;
    for (let i = 0; i < pts.length; i += 2) {
      const x = pts[i]!;
      const y = pts[i + 1]!;
      if (x < minx) minx = x;
      if (x > maxx) maxx = x;
      if (y < miny) miny = y;
      if (y > maxy) maxy = y;
    }
    return { node, pts, minx, miny, maxx, maxy };
  }

  private trace(pts: number[]): void {
    this.ctx.moveTo(pts[0]!, pts[1]!);
    for (let i = 2; i < pts.length; i += 2) this.ctx.lineTo(pts[i]!, pts[i + 1]!);
    this.ctx.closePath();
  }

  private label(cell: Cell, camera: Polar): void {
    if (cell.maxx - cell.minx < 30 || cell.maxy - cell.miny < 12) return;
    const { ctx, cx, cy, R } = this;
    const node = cell.node;
    const anchor = labelPoint(node, camera);
    const z = project(anchor, camera);
    // The cell's size where the label goes, measured on the spot: its arc
    // there and its depth, in pixels. The bounding box overstates thin
    // arcs near the rim.
    const px = scaleAt(z) * R;
    const across = node.parent ? (node.t1! - node.t0!) * Math.sinh(anchor.rho) * px : 2 * node.r1! * px;
    const deep = node.parent ? Math.min(node.r1! - node.r0!, 1.4) * px : 2 * node.r1! * px;
    // Bigger text nearer the middle, as the calendar does.
    const near = 1 - (z.x * z.x + z.y * z.y);
    const size = Math.round(11 + 5 * Math.min(1, near));
    if (deep < size * 1.3 || across < 30) return;
    const font = `${node.parent ? 500 : 600} ${size}px ${theme.font}`;
    const full = node.parent ? node.n : (this.rootName ?? node.n);
    const name = this.fit(full, Math.min(across, 260) * 0.85, font);
    if (name.length < 3 && name !== full) return;
    const twoLines = deep > 2.8 * size;
    // A root with nothing in it says so, rather than leaving an unexplained disc.
    const empty = !node.parent && !node.c?.length;
    const x = cx + z.x * R;
    const y = cy + z.y * R;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillStyle = textOn(nodeColor(node));
    ctx.font = font;
    ctx.fillText(name, x, twoLines ? y - size * 0.55 : y);
    if (twoLines) {
      ctx.globalAlpha = 0.8;
      ctx.font = `400 ${size - 1}px ${theme.font}`;
      ctx.fillText(formatBytes(node.s), x, y + size * 0.65);
      ctx.globalAlpha = 1;
    }
    if (empty) {
      ctx.fillStyle = theme.textMuted;
      ctx.font = `400 ${size - 2}px ${theme.font}`;
      ctx.fillText("Nothing in here", x, y + size * (twoLines ? 2 : 1.2));
    }
  }

  private measure(text: string, font: string): number {
    const key = `${font}|${text}`;
    let w = this.widths.get(key);
    if (w === undefined) {
      this.ctx.font = font;
      w = this.ctx.measureText(text).width;
      if (this.widths.size > 50_000) this.widths.clear();
      this.widths.set(key, w);
    }
    return w;
  }

  private fit(text: string, maxWidth: number, font: string): string {
    if (this.measure(text, font) <= maxWidth) return text;
    let lo = 0;
    let hi = text.length;
    while (lo < hi) {
      const mid = Math.ceil((lo + hi) / 2);
      if (this.measure(text.slice(0, mid) + "…", font) <= maxWidth) lo = mid;
      else hi = mid - 1;
    }
    return text.slice(0, lo) + "…";
  }

  /** The cell under a screen point, or nothing in the empty space past the outermost cells. */
  hitTest(root: TreeNode, camera: Polar, x: number, y: number): TreeNode | undefined {
    const z = this.toDisk(x, y);
    if (z.x * z.x + z.y * z.y >= 1) return undefined;
    const p = unproject(z, camera);
    const node = locate(root, p);
    return p.rho <= node.r1! ? node : undefined;
  }
}

/**
 * Where a cell's label goes: the point of the cell nearest the camera,
 * kept a little inside its edges. A ring wrapped around the view gets its
 * name right where you are, not at some far-off middle, and labels slide
 * along as you pan.
 */
function labelPoint(node: TreeNode, camera: Polar): Polar {
  if (!node.parent) return { rho: 0, theta: 0 };
  const t0 = node.t0!;
  const t1 = node.t1!;
  const r0 = node.r0!;
  const r1 = node.r1!;
  const TAU = 2 * Math.PI;
  const width = t1 - t0;
  const margin = Math.min(width / 2, 0.15 * width + 0.6 / Math.sinh(Math.max(r1 - 0.4, 0.1)));
  const into = (((camera.theta - t0) % TAU) + TAU) % TAU;
  let theta: number;
  if (into <= width) theta = t0 + Math.min(width - margin, Math.max(margin, into));
  else theta = into - width < TAU - into ? t1 - margin : t0 + margin;
  const depth = r1 - r0;
  const rho = Math.min(r1 - 0.35 * depth, Math.max(r0 + 0.35 * depth, camera.rho));
  return { rho, theta };
}

/** Index of the first kid (kids are in angle order) whose cell ends after angle a. */
function firstEndingAfter(kids: TreeNode[], a: number): number {
  let lo = 0;
  let hi = kids.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (kids[mid]!.t1! <= a) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}
