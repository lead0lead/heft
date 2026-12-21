// Themes: every color heft draws comes from one of these named slots, so a
// theme is just a set of values for them. The names are the contract the
// native app's ~/.config/heft/theme.toml will use, so a theme made against
// the prototype keeps working.
//
// The file-type colors were chosen by search, not by eye: six hues held
// within 10° of intuitive anchors (video crimson, images gold, audio violet,
// documents blue, archives teal, apps green), with lightness varied, so
// that every pair stays apart for protanopes and deuteranopes (OKLab
// ΔE ≥ 9.9 in both modes) and for everyone else (≥ 18.7). Any two file types can sit side by
// side in the map, so all pairs count, not just neighbours. Caches, trash
// and other are quiet grays on purpose: they're the space you mostly don't
// care about.

import type { Category } from "./categories";

export interface Theme {
  name: string;
  dark: boolean;
  /** The page around the disk. */
  background: string;
  /** The disk itself. */
  disk: string;
  /** The disk's edge and quiet lines (picker spokes). */
  rim: string;
  /** The hairline gaps between cells. */
  gap: string;
  /** The root disc in the middle of a map, and the picker's discs. */
  root: string;
  text: string;
  textMuted: string;
  /** Labels on fills, chosen per fill for contrast. */
  textOnDark: string;
  textOnLight: string;
  /** The reticle and keyboard focus. Neutral by default, so it never reads as a file type. */
  accent: string;
  /** CSS font family for all text. */
  font: string;
  /** Used and free space in the picker's rings, where no breakdown is known. */
  used: string;
  free: string;
  /** How far folders are mixed toward the disk color: at least this, more for mixed contents (0–1). */
  folderTint: number;
  categories: Record<Category, string>;
}

export const LIGHT: Theme = {
  name: "heft light",
  dark: false,
  background: "#e9e6e0",
  disk: "#f4f2ee",
  rim: "#cfc9bd",
  gap: "#f4f2ee",
  root: "#fbfaf7",
  text: "#1d1d24",
  textMuted: "#6b6b75",
  textOnDark: "#ffffff",
  textOnLight: "#1d1d24",
  accent: "#1d1d24",
  font: "system-ui, sans-serif",
  used: "#9b958a",
  free: "#e2ddd2",
  folderTint: 0.2,
  categories: {
    video: "#9d1135",
    images: "#d79e08",
    audio: "#b472e1",
    documents: "#2c4eb7",
    archives: "#17b7ab",
    apps: "#308a14",
    cache: "#998d7e",
    trash: "#6b6b75",
    other: "#bdb8ae",
  },
};

export const DARK: Theme = {
  name: "heft dark",
  dark: true,
  background: "#111111",
  disk: "#1a1a19",
  rim: "#34332f",
  gap: "#1a1a19",
  root: "#2a2926",
  text: "#f0efec",
  textMuted: "#a19f98",
  textOnDark: "#f0efec",
  textOnLight: "#111111",
  accent: "#f0efec",
  font: "system-ui, sans-serif",
  used: "#6e6a62",
  free: "#2f2e2b",
  folderTint: 0.25,
  categories: {
    video: "#cb445a",
    images: "#ba8904",
    audio: "#8544af",
    documents: "#618bf9",
    archives: "#04a89d",
    apps: "#237701",
    cache: "#7d7366",
    trash: "#8a8a95",
    other: "#4d4b46",
  },
};

/** Builds a theme from a base16 (or base24) scheme, in its YAML or JSON form. */
export function fromBase16(text: string): Theme {
  const base: Record<string, string> = {};
  for (const m of text.matchAll(/["']?(base0[0-9A-Fa-f])["']?\s*:\s*["']?#?([0-9a-fA-F]{6})/g)) {
    base[m[1]!.slice(0, 5) + m[1]![5]!.toUpperCase()] = `#${m[2]!.toLowerCase()}`;
  }
  const missing = [0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15]
    .map((i) => `base0${i.toString(16).toUpperCase()}`)
    .filter((k) => !base[k]);
  if (missing.length) throw new Error(`missing ${missing.join(", ")}`);
  // A quoted name runs to its closing quote (it may contain commas); a bare
  // YAML one to the end of the line.
  const named = text.match(/["']?(?:scheme|name)["']?\s*:\s*(?:"([^"]*)"|'([^']*)'|([^\n,}]+))/);
  const name = (named?.[1] ?? named?.[2] ?? named?.[3])?.trim() || "base16";
  const b = (k: string) => base[k]!;
  const dark = luminance(b("base00")) < 0.4;
  return {
    name,
    dark,
    background: b("base01"),
    disk: b("base00"),
    rim: b("base02"),
    gap: b("base00"),
    // Between the disk and the rim, so the root stands apart from the disk
    // in every scheme. base01 often does, but in some (Catppuccin) it's
    // darker than base00, and the root would read as a hole.
    root: mixHex(b("base00"), b("base02"), 0.6),
    text: b("base05"),
    textMuted: b("base04"),
    textOnDark: dark ? b("base05") : b("base00"),
    textOnLight: dark ? b("base00") : b("base05"),
    accent: b("base05"),
    font: "system-ui, sans-serif",
    used: b("base03"),
    free: b("base02"),
    folderTint: 0.25,
    categories: {
      video: b("base08"),
      images: b("base0A"),
      audio: b("base0E"),
      documents: b("base0D"),
      archives: b("base0C"),
      apps: b("base0B"),
      cache: b("base0F"),
      trash: b("base03"),
      other: b("base04"),
    },
  };
}

/** The theme as the native app's theme.toml will read it. */
export function toToml(t: Theme): string {
  const snake = (k: string) => k.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);
  const lines = [`name = "${t.name}"`, `dark = ${t.dark}`];
  for (const [k, v] of Object.entries(t)) {
    if (k === "name" || k === "dark" || k === "categories") continue;
    lines.push(`${snake(k)} = ${typeof v === "number" ? v : `"${v}"`}`);
  }
  lines.push("", "[categories]");
  for (const [k, v] of Object.entries(t.categories)) lines.push(`${k} = "${v}"`);
  return lines.join("\n") + "\n";
}

/** "#rrggbb" a share t of the way from a to b. */
function mixHex(a: string, b: string, t: number): string {
  const x = parseInt(a.slice(1), 16);
  const y = parseInt(b.slice(1), 16);
  const ch = (shift: number) => {
    const u = (x >> shift) & 255;
    return Math.round(u + (((y >> shift) & 255) - u) * t);
  };
  return `#${((ch(16) << 16) | (ch(8) << 8) | ch(0)).toString(16).padStart(6, "0")}`;
}

/** Relative luminance, 0–1, of "#rrggbb". */
export function luminance(hex: string): number {
  const n = parseInt(hex.slice(1), 16);
  const ch = (v: number) => {
    v /= 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * ch((n >> 16) & 255) + 0.7152 * ch((n >> 8) & 255) + 0.0722 * ch(n & 255);
}
