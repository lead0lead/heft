// The disk picker: a small hyperbolic world of its own, with "This
// computer" in the middle and Home and each disk as a disc around it. A
// disc has exactly the map's root radius, so when one sits in the middle of
// the view it looks just like the root of that disk's map: switching
// between the two is seamless.

import { CATEGORIES, breakdown } from "./categories";
import { formatBytes } from "./format";
import { type Disk, type Polar, distance, project, scaleAt, translate, unproject } from "./hyper";
import type { TreeNode } from "./layout";
import { colorOf } from "./colors";
import { theme } from "./theme";
import { tuning } from "./tuning";

export interface Place {
  name: string;
  /** Folder to scan for it: a mount point, or the home folder. */
  path: string;
  /** For disks: capacity and how much is used, in bytes. */
  total?: number;
  used?: number;
  tree?: TreeNode;
  status?: "scanning" | "unavailable";
  /** Why it can't be opened, when it can't. */
  problem?: string;
  /** When its tree was scanned (Unix seconds). */
  scannedAt?: number;
  /** Where its disc sits in the picker's world. */
  at: Polar;
}

/** How far the usage ring reaches beyond the disc (hyperbolic units). */
const RING = 0.4;

/** Places discs around the middle, far enough apart that their rings don't touch. */
export function arrange(places: Omit<Place, "at">[]): Place[] {
  const n = places.length;
  const reach = tuning.rootRadius + RING;
  let d = reach + 0.3;
  // Neighbours are 2π/n apart: push out until they're 2·reach + a gap apart.
  while (n > 1 && distance({ rho: d, theta: 0 }, { rho: d, theta: (2 * Math.PI) / n }) < 2 * reach + 0.5) d += 0.05;
  return places.map((p, i) => ({ ...p, at: { rho: d, theta: -Math.PI / 2 + (2 * Math.PI * i) / n } }));
}

export class PickerView {
  private ctx: CanvasRenderingContext2D;
  private cx = 0;
  private cy = 0;
  private R = 1;

  constructor(private canvas: HTMLCanvasElement) {
    this.ctx = canvas.getContext("2d")!;
  }

  resize(cx: number, cy: number, R: number): void {
    this.cx = cx;
    this.cy = cy;
    this.R = R;
  }

  draw(camera: Polar, places: Place[], hovered: Place | undefined, now: number): void {
    const { ctx, cx, cy, R } = this;
    ctx.clearRect(0, 0, this.canvas.clientWidth, this.canvas.clientHeight);
    ctx.beginPath();
    ctx.arc(cx, cy, R, 0, 2 * Math.PI);
    ctx.fillStyle = theme.disk;
    ctx.fill();

    // Spokes from the middle to each place, along the geodesics joining them.
    ctx.beginPath();
    for (const place of places) {
      for (let i = 0; i <= 24; i++) {
        const rho = 0.35 + ((place.at.rho - tuning.rootRadius - RING - 0.35) * i) / 24;
        const [x, y] = this.screen(project({ rho, theta: place.at.theta }, camera));
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
    }
    ctx.strokeStyle = theme.rim;
    ctx.lineWidth = 1;
    ctx.stroke();

    const hubZ = project({ rho: 0, theta: 0 }, camera);
    const [hx, hy] = this.screen(hubZ);
    const hubSize = Math.min(13, scaleAt(hubZ) * this.R * 0.07);
    if (hubSize >= 8) {
      ctx.fillStyle = theme.textMuted;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.font = `500 ${Math.round(hubSize)}px ${theme.font}`;
      ctx.fillText("This computer", hx, hy);
    }

    for (const place of places) this.place(place, camera, place === hovered, now);

    ctx.beginPath();
    ctx.arc(cx, cy, R, 0, 2 * Math.PI);
    ctx.strokeStyle = theme.rim;
    ctx.stroke();
  }

  private screen(z: Disk): [number, number] {
    return [this.cx + z.x * this.R, this.cy + z.y * this.R];
  }

  /** Screen points of the circle of hyperbolic radius r around a place, from angle a0 to a1. */
  private around(z: Disk, r: number, a0: number, a1: number, out: number[]): void {
    const k = Math.tanh(r / 2);
    const n = Math.max(2, Math.ceil(((a1 - a0) / (2 * Math.PI)) * 96));
    for (let i = 0; i <= n; i++) {
      const a = a0 + ((a1 - a0) * i) / n;
      const [x, y] = this.screen(translate({ x: k * Math.cos(a), y: k * Math.sin(a) }, z));
      out.push(x, y);
    }
  }

  private place(place: Place, camera: Polar, hovered: boolean, now: number): void {
    const { ctx } = this;
    const z = project(place.at, camera);
    const inner = tuning.rootRadius;
    const outer = inner + RING;

    // The ring: used space in the colors of what fills it (when scanned),
    // then the free space.
    const segments: [number, string][] = [];
    const total = place.total ?? place.tree?.s ?? 0;
    const used = place.used ?? place.tree?.s ?? 0;
    if (place.tree && total > 0) {
      const b = breakdown(place.tree);
      const scanned = CATEGORIES.reduce((s, c) => s + b[c.id], 0);
      // Space used outside the scanned folder (the system, other users).
      if (used > scanned) segments.push([(used - scanned) / total, theme.used]);
      for (const c of CATEGORIES) if (b[c.id] > 0) segments.push([b[c.id] / total, colorOf(c.id)]);
    } else if (total > 0) {
      segments.push([used / total, theme.used]);
    }
    const filled = segments.reduce((s, [f]) => s + f, 0);
    if (filled < 1) segments.push([1 - filled, theme.free]);
    let a = -Math.PI / 2;
    for (const [fraction, color] of segments) {
      const b = a + 2 * Math.PI * fraction;
      const pts: number[] = [];
      this.around(z, outer, a, b, pts);
      const inside: number[] = [];
      this.around(z, inner, a, b, inside);
      for (let i = inside.length - 2; i >= 0; i -= 2) pts.push(inside[i]!, inside[i + 1]!);
      this.fillPolygon(pts, color);
      a = b;
    }

    const disc: number[] = [];
    this.around(z, inner, 0, 2 * Math.PI, disc);
    this.fillPolygon(disc, theme.root);
    if (hovered) {
      const edge: number[] = [];
      this.around(z, outer, 0, 2 * Math.PI, edge);
      this.tracePolygon(edge);
      ctx.lineWidth = 2;
      ctx.strokeStyle = theme.text;
      ctx.stroke();
    }

    // Text sized to the disc as it appears, and left out where it won't fit.
    // Centered on the disc as drawn: a circle's hyperbolic center sits off
    // its drawn center, toward the rim.
    let x = 0;
    let y = 0;
    for (let i = 0; i < disc.length; i += 2) {
      x += disc[i]!;
      y += disc[i + 1]!;
    }
    x /= disc.length / 2;
    y /= disc.length / 2;
    const discPx = inner * scaleAt(z) * this.R;
    const size = Math.min(16, discPx / 4);
    if (size < 7) return;
    const width = 1.7 * discPx;
    // Each line has fallbacks, longest first; the first that fits is used.
    const notes: string[] = [];
    if (place.status === "scanning") notes.push(`Scanning${".".repeat(1 + (Math.floor(now / 400) % 3))}`);
    else if (place.status === "unavailable") notes.push(place.problem ?? "Unavailable", "Unavailable");
    else if (place.total) notes.push(`of ${formatBytes(total)} · ${formatBytes(total - used)} free`, `${formatBytes(total - used)} free`);
    const lines: [string[], string, string][] = [
      [[place.name], `600 ${Math.round(size)}px ${theme.font}`, theme.text],
      [[formatBytes(used)], `400 ${Math.round(size * 1.3)}px ${theme.font}`, theme.text],
    ];
    if (notes.length && size >= 9) lines.push([notes, `400 ${Math.round(size * 0.8)}px ${theme.font}`, theme.textMuted]);
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    const step = size * 1.25;
    lines.forEach(([options, font, color], i) => {
      ctx.font = font;
      const text = options.find((t) => ctx.measureText(t).width <= width);
      if (!text) return;
      ctx.fillStyle = color;
      ctx.fillText(text, x, y + (i - (lines.length - 1) / 2) * step);
    });
  }

  private tracePolygon(pts: number[]): void {
    const { ctx } = this;
    ctx.beginPath();
    ctx.moveTo(pts[0]!, pts[1]!);
    for (let i = 2; i < pts.length; i += 2) ctx.lineTo(pts[i]!, pts[i + 1]!);
    ctx.closePath();
  }

  private fillPolygon(pts: number[], color: string): void {
    this.tracePolygon(pts);
    this.ctx.fillStyle = color;
    this.ctx.fill();
  }

  /** The place whose disc or ring is under a screen point. */
  hitTest(places: Place[], camera: Polar, x: number, y: number): Place | undefined {
    const z = { x: (x - this.cx) / this.R, y: (y - this.cy) / this.R };
    if (z.x * z.x + z.y * z.y >= 1) return undefined;
    const p = unproject(z, camera);
    return places.find((place) => distance(p, place.at) <= tuning.rootRadius + RING);
  }
}
