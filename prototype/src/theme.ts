// The theme in use, shared by everything that draws. "auto" follows the
// desktop's light or dark setting. The themes themselves are in themes.ts.

import { DARK, LIGHT, type Theme } from "./themes";

export type { Theme } from "./themes";
export { fromBase16, toToml } from "./themes";

// The theme in use. "auto" follows the desktop's light or dark setting.
export type ThemeChoice = "auto" | "light" | "dark" | "custom";

const KEY = "heft-theme";
const listeners: (() => void)[] = [];
let choice: ThemeChoice = "auto";
let custom: Theme | undefined;
const systemDark = window.matchMedia("(prefers-color-scheme: dark)");

export let theme: Theme = LIGHT;

export function onThemeChange(f: () => void): void {
  listeners.push(f);
}

export function themeChoice(): { choice: ThemeChoice; custom?: Theme } {
  return { choice, custom };
}

export function chooseTheme(next: ThemeChoice, customTheme?: Theme): void {
  choice = next;
  if (customTheme) custom = customTheme;
  localStorage.setItem(KEY, JSON.stringify({ choice, custom }));
  update();
}

function update(): void {
  theme =
    choice === "light" ? LIGHT : choice === "dark" ? DARK : choice === "custom" && custom ? custom : systemDark.matches ? DARK : LIGHT;
  const root = document.documentElement.style;
  root.setProperty("color-scheme", theme.dark ? "dark" : "light");
  root.setProperty("--font", theme.font);
  for (const [k, v] of Object.entries(theme)) {
    if (typeof v === "string" && v.startsWith("#")) root.setProperty(`--${k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`, v);
  }
  for (const f of listeners) f();
}

try {
  const saved = JSON.parse(localStorage.getItem(KEY) ?? "{}");
  if (saved.choice) choice = saved.choice;
  if (saved.custom) custom = saved.custom;
} catch {
  // A broken saved theme just means the default.
}
systemDark.addEventListener("change", update);
update();
