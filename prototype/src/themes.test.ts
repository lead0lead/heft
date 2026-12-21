import { describe, expect, it } from "vitest";
import { DARK, LIGHT, fromBase16, luminance, toToml } from "./themes";

const gruvbox = `
scheme: "Gruvbox dark, medium"
author: "Dawid Kurek"
base00: "282828"
base01: "3c3836"
base02: "504945"
base03: "665c54"
base04: "bdae93"
base05: "d5c4a1"
base06: "ebdbb2"
base07: "fbf1c7"
base08: "fb4934"
base09: "fe8019"
base0A: "fabd2f"
base0B: "b8bb26"
base0C: "8ec07c"
base0D: "83a598"
base0E: "d3869b"
base0F: "d65d0e"
`;

describe("base16 import", () => {
  it("maps a scheme onto heft's colors", () => {
    const t = fromBase16(gruvbox);
    expect(t.name).toBe("Gruvbox dark, medium");
    expect(t.dark).toBe(true);
    expect(t.disk).toBe("#282828");
    expect(t.text).toBe("#d5c4a1");
    expect(t.categories.video).toBe("#fb4934");
    expect(t.categories.documents).toBe("#83a598");
  });

  it("reads the JSON form too", () => {
    const json = JSON.stringify(Object.fromEntries([...gruvbox.matchAll(/(base0\w): "(\w+)"/g)].map((m) => [m[1], m[2]])));
    expect(fromBase16(json).categories.apps).toBe("#b8bb26");
  });

  it("says which colors are missing", () => {
    expect(() => fromBase16('base00: "282828"')).toThrow(/base01/);
  });
});

describe("theme file", () => {
  it("writes every slot as TOML, file types in their own table", () => {
    const toml = toToml(LIGHT);
    expect(toml).toContain('name = "heft light"');
    expect(toml).toContain('text_muted = "#6b6b75"');
    expect(toml).toContain("folder_tint = 0.2");
    expect(toml).toMatch(/\[categories\]\nvideo = "#9d1135"/);
  });
});

describe("defaults", () => {
  it("are light and dark where they say", () => {
    expect(luminance(LIGHT.disk)).toBeGreaterThan(0.8);
    expect(luminance(DARK.disk)).toBeLessThan(0.02);
  });

  it("keep text readable on their own surfaces (4.5:1)", () => {
    const ratio = (a: string, b: string) => {
      const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
      return (hi! + 0.05) / (lo! + 0.05);
    };
    for (const t of [LIGHT, DARK]) {
      expect(ratio(t.text, t.disk)).toBeGreaterThan(4.5);
      expect(ratio(t.textMuted, t.disk)).toBeGreaterThan(4.5);
    }
  });
});
