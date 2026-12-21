// The panel beside the disk: what's under the reticle (or hovered in the
// picker), its numbers, and what you can do with it.

import { type Breakdown, CATEGORIES, type Category } from "./categories";
import { colorOf } from "./colors";
import { formatBytes } from "./format";

export interface Action {
  label: string;
  run: () => void;
  /** Set apart and styled as the risky one. */
  danger?: boolean;
  /** Shown but unavailable, with the reason as a tooltip. */
  unavailable?: string;
}

export interface InfoContent {
  title: string;
  facts: string[];
  kind?: Category;
  breakdown?: Breakdown;
  path?: string;
  /** URL of a preview image, if there might be one. */
  preview?: string;
  actions?: Action[];
}

/** Bumped on every render, so a preview that arrives late for an item no longer shown is dropped. */
let rendering = 0;
/** Wait this long on an item before asking for its preview, so panning past files doesn't fetch each one. */
const PREVIEW_DELAY_MS = 150;

export function renderInfo(panel: HTMLElement, content: InfoContent): void {
  const render = ++rendering;
  const parts: HTMLElement[] = [];
  if (content.preview) {
    const img = el("img");
    img.className = "preview";
    img.alt = "";
    img.hidden = true;
    img.onload = () => (img.hidden = false);
    img.onerror = () => img.remove();
    const src = content.preview;
    setTimeout(() => {
      if (render === rendering) img.src = src;
    }, PREVIEW_DELAY_MS);
    parts.push(img);
  }
  parts.push(el("strong", content.title));
  if (content.kind) {
    const kind = el("div");
    kind.className = "kind";
    const dot = el("i");
    dot.style.background = colorOf(content.kind);
    kind.append(dot, CATEGORIES.find((c) => c.id === content.kind)!.label);
    parts.push(kind);
  }
  for (const fact of content.facts) parts.push(el("div", fact));
  if (content.breakdown) parts.push(...breakdownRows(content.breakdown));
  if (content.path) {
    const path = el("div", content.path);
    path.className = "path";
    parts.push(path);
  }
  if (content.actions?.length) parts.push(actionButtons(content.actions));
  panel.replaceChildren(...parts);
}

function breakdownRows(b: Breakdown): HTMLElement[] {
  const total = CATEGORIES.reduce((sum, c) => sum + b[c.id], 0);
  const bar = el("div");
  bar.className = "bar";
  const rows = el("div");
  rows.className = "rows";
  for (const c of CATEGORIES) {
    const bytes = b[c.id];
    if (total === 0 || bytes / total < 0.001) continue;
    const segment = el("span");
    segment.style.background = colorOf(c.id);
    segment.style.flexGrow = String(bytes);
    bar.append(segment);
    const dot = el("i");
    dot.style.background = colorOf(c.id);
    const row = el("div");
    row.append(dot, el("span", c.label), el("b", formatBytes(bytes)), el("em", `${Math.round((100 * bytes) / total)}%`));
    rows.append(row);
  }
  return [bar, rows];
}

function actionButtons(actions: Action[]): HTMLElement {
  const box = el("div");
  box.className = "actions";
  for (const a of actions) {
    const button = el("button", a.label);
    if (a.danger) button.className = "danger";
    if (a.unavailable) {
      button.disabled = true;
      button.title = a.unavailable;
    } else {
      button.onclick = a.run;
    }
    box.append(button);
  }
  return box;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (text !== undefined) e.textContent = text;
  return e;
}

/** "3 Mar 2025" for a Unix time in seconds. */
export const formatDate = (seconds: number): string =>
  new Date(seconds * 1000).toLocaleDateString("en", { day: "numeric", month: "short", year: "numeric" });

/** "just now", "4 min ago", "2 h ago", or the date. */
export function formatAge(seconds: number, now = Date.now() / 1000): string {
  const age = now - seconds;
  if (age < 60) return "just now";
  if (age < 3600) return `${Math.floor(age / 60)} min ago`;
  if (age < 86400) return `${Math.floor(age / 3600)} h ago`;
  return formatDate(seconds);
}
