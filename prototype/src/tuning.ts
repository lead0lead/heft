// Values that decide how the disk looks and moves, adjustable live from the
// tuning panel (T) while we look for the right feel. They're saved in the
// browser, so a reload keeps them.

export type Easing = "inOutCubic" | "outCubic" | "inOutSine" | "outQuart";

export const easings: Record<Easing, (t: number) => number> = {
  inOutCubic: (t) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2),
  outCubic: (t) => 1 - (1 - t) ** 3,
  inOutSine: (t) => -(Math.cos(Math.PI * t) - 1) / 2,
  outQuart: (t) => 1 - (1 - t) ** 4,
};

export const defaults = {
  /** Hyperbolic radius of the root's disc. */
  rootRadius: 0.9,
  /** How wide (hyperbolic units) a cell gets before its children start. */
  cellWidth: 1.6,
  /** Shortest and longest a cell may reach outward. */
  minDepth: 0.8,
  maxDepth: 7,
  /** Cells narrower than this on screen (px) aren't drawn; at the rim they'd only be texture. */
  minCellPx: 3,
  /** Glide duration: a base, plus this much per unit travelled, up to a cap (ms). */
  glideBase: 280,
  glidePerUnit: 90,
  glideMax: 900,
  easing: "inOutCubic" as Easing,
  /** Whether a fast drag keeps gliding after release, and how quickly it slows (per 1/60 s). */
  fling: true,
  friction: 0.93,
};

export type Tuning = typeof defaults;

const KEY = "heft-tuning-v4";

export const tuning: Tuning = { ...defaults, ...loadSaved() };

function loadSaved(): Partial<Tuning> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}");
  } catch {
    return {};
  }
}

export function save(): void {
  localStorage.setItem(KEY, JSON.stringify(tuning));
}

export function reset(): void {
  Object.assign(tuning, defaults);
  localStorage.removeItem(KEY);
}
