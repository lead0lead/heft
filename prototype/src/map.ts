// Draws the map: every cell near enough to the camera, as a polygon sampled
// in world coordinates and projected into the Poincaré disk, so cells curve
// the way hyperbolic space does.

import { nodeColor, textOn } from "./colors";
import { formatBytes } from "./format";
import { type Disk, type Polar, Projector, project, scaleAt, unproject, wedgeDistance } from "./hyper";
import { type TreeNode, kidsOf, locate, placeKids } from "./layout";
import { tuning } from "./tuning";

const BACKGROUND = "#f4f2ee";
const FONT = "system-ui, sans-serif";
/** Cells smaller than this on screen (px) aren't drawn; at the rim they'd only be texture. */
const MIN_CELL_PX = 2.5;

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
  private cx = 0;
  private cy = 0;
  R = 1;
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

  draw(root: TreeNode, camera: Polar, current: TreeNode | undefined, hovered: TreeNode | undefined): number {
    const { ctx, cx, cy, R } = this;
    ctx.clearRect(0, 0, this.width, this.height);
    ctx.save();
    ctx.beginPath();
    ctx.arc(cx, cy, R, 0, 2 * Math.PI);
    ctx.fillStyle = BACKGROUND;
    ctx.fill();

    // Beyond this distance a cell is under MIN_CELL_PX: the disk's scale
    // falls off as about 2R·e^−d per unit, and cells are about cellWidth
    // across. The number of cells within reach grows as e^d, so this cutoff
    // decides most of the frame's cost.
    const cutoff = Math.log((2 * R * tuning.cellWidth) / MIN_CELL_PX);
    const cells: Cell[] = [];
    const projector = new Projector(camera, cx, cy, R);

    const visit = (node: TreeNode) => {
      if (node.parent) {
        const region = wedgeDistance(camera, node.t0!, node.t1!, node.r0!);
        if (region > cutoff) return;
        // The cell itself ends at r1; its subtree may still be near.
        const own = wedgeDistance(camera, node.t0!, node.t1!, node.r0!, node.r1!);
        const extent = Math.max((node.t1! - node.t0!) * Math.sinh(node.r1!), node.r1! - node.r0!);
        if (2 * R * Math.exp(-own) * extent >= MIN_CELL_PX) cells.push(this.polygon(node, projector));
      } else {
        cells.push(this.polygon(node, projector));
      }
      // All kids start at r1; if that's out of reach, so are they.
      if (node.r1! - camera.rho > cutoff) return;
      placeKids(node);
      for (const kid of kidsOf(node)) visit(kid);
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
    ctx.strokeStyle = BACKGROUND;
    ctx.stroke();

    for (const [node, width, color] of [
      [current, 1.5, "rgba(29, 29, 36, 0.45)"],
      [hovered, 2, "#1d1d24"],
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
    ctx.restore();

    ctx.beginPath();
    ctx.arc(cx, cy, R, 0, 2 * Math.PI);
    ctx.lineWidth = 1;
    ctx.strokeStyle = "#cfc9bd";
    ctx.stroke();
    // The reticle marks the point the breadcrumb describes.
    ctx.strokeStyle = "rgba(196, 85, 59, 0.6)";
    ctx.beginPath();
    ctx.moveTo(cx - 6, cy);
    ctx.lineTo(cx + 6, cy);
    ctx.moveTo(cx, cy - 6);
    ctx.lineTo(cx, cy + 6);
    ctx.stroke();
    return cells.length;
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
    const font = `${node.parent ? 500 : 600} ${size}px ${FONT}`;
    const name = this.fit(node.n, Math.min(across, 260) * 0.85, font);
    if (name.length < 3 && name !== node.n) return;
    const twoLines = deep > 2.8 * size;
    const x = cx + z.x * R;
    const y = cy + z.y * R;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillStyle = textOn(nodeColor(node));
    ctx.font = font;
    ctx.fillText(name, x, twoLines ? y - size * 0.55 : y);
    if (twoLines) {
      ctx.globalAlpha = 0.8;
      ctx.font = `400 ${size - 1}px ${FONT}`;
      ctx.fillText(formatBytes(node.s), x, y + size * 0.65);
      ctx.globalAlpha = 1;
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
