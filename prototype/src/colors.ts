// Cell colors: files take their category's color, folders a tint of what
// they mostly hold.

import { type Category, colorOf, dominant } from "./categories";
import type { TreeNode } from "./layout";

const colors = new WeakMap<TreeNode, string>();

export function nodeColor(node: TreeNode): string {
  let color = colors.get(node);
  if (!color) {
    color = computeColor(node);
    colors.set(node, color);
  }
  return color;
}

function computeColor(node: TreeNode): string {
  if (!node.parent) return "#fbfaf7";
  if (node.k === "g") return "#d9d4c9";
  if (node.x) return "#cfd3d8";
  const { category, share } = dominant(node);
  const color = colorOf(category as Category);
  if (node.k !== "d") return color;
  // Folders are tinted by what they mostly hold: strongly if it's nearly
  // all one kind, faintly if it's a mix.
  // In five steps, so there are few distinct colors to fill.
  const mixed = Math.round((1 - share) * 4) / 4;
  return mix(color, "#efece6", 0.2 + 0.5 * mixed);
}

/** Parses "#rrggbb" or "rgb(r, g, b)". */
function rgb(color: string): [number, number, number] {
  if (color.startsWith("#")) {
    const n = parseInt(color.slice(1), 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  const [r, g, b] = color.match(/\d+/g)!.map(Number);
  return [r!, g!, b!];
}

export function mix(a: string, b: string, t: number): string {
  const x = rgb(a);
  const y = rgb(b);
  const ch = (i: number) => Math.round(x[i]! + (y[i]! - x[i]!) * t);
  return `rgb(${ch(0)}, ${ch(1)}, ${ch(2)})`;
}

/** Dark or light text, whichever reads better on a fill. */
export function textOn(fill: string): string {
  const [r, g, b] = rgb(fill);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 150 ? "#1d1d24" : "#ffffff";
}
