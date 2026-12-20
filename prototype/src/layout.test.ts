import { describe, expect, it } from "vitest";
import { breakdown, dominant } from "./categories";
import { type TreeNode, kidRanges, kidsOf, pathTo, placeWithin } from "./layout";
import { tuning } from "./tuning";

const file = (n: string, s: number): TreeNode => ({ n, k: "f", s, a: s, m: 0 });

function dir(n: string, c: TreeNode[]): TreeNode {
  const sorted = [...c].sort((a, b) => b.s - a.s);
  return { n, k: "d", s: sorted.reduce((t, x) => t + x.s, 0), a: 0, f: 0, m: 0, c: sorted };
}

describe("grouping", () => {
  it("keeps large items and groups the small tail", () => {
    const small = Array.from({ length: 30 }, (_, i) => file(`small${i}`, 1));
    const d = dir("d", [file("big", 900), file("mid", 70), ...small]);
    const kids = kidsOf(d);
    expect(kids.map((k) => k.n)).toEqual(["big", "mid", "30 small items"]);
    expect(kids[2]!.k).toBe("g");
    expect(kids[2]!.s).toBe(30);
    expect(kids.every((k) => k.parent === d)).toBe(true);
  });

  it("doesn't group a single small item", () => {
    const d = dir("d", [file("big", 1000), file("tiny", 1)]);
    expect(kidsOf(d).map((k) => k.n)).toEqual(["big", "tiny"]);
  });

  it("opening a group shows its items, regrouping their own small tail", () => {
    const items = [file("a", 50), file("b", 30), ...Array.from({ length: 200 }, (_, i) => file(`t${i}`, 0.01))];
    const d = dir("d", [file("huge", 100_000), ...items]);
    const group = kidsOf(d).find((k) => k.k === "g")!;
    const inside = kidsOf(group);
    expect(inside[0]!.n).toBe("a");
    expect(inside[1]!.n).toBe("b");
    expect(inside.at(-1)!.k).toBe("g");
    expect(inside.every((k) => k.parent === group)).toBe(true);
  });

  it("splits a group of equally tiny items into chunks so opening it makes progress", () => {
    const d = dir("cache", Array.from({ length: 50_000 }, (_, i) => file(`f${i}`, 1)));
    const chunks = kidsOf(d);
    const most = Math.floor(1 / (2 * tuning.minShare));
    expect(chunks.length).toBeLessThanOrEqual(most);
    expect(chunks[0]!.n).toBe("Items 1–1,000");
    expect(chunks.reduce((t, c) => t + c.s, 0)).toBe(50_000);
    // Each chunk is a fair share of the folder, and has fewer items.
    for (const c of chunks) expect(c.s / d.s).toBeGreaterThanOrEqual(tuning.minShare);
    expect(kidsOf(chunks[0]!).length).toBeLessThan(1000);
  });
});

describe("placement", () => {
  const tree = dir("root", [
    dir("a", [file("a1", 30), file("a2", 10)]),
    dir("b", [file("b1", 60)]),
  ]);

  it("splits the circle by size", () => {
    const ranges = kidRanges(tree);
    expect(kidsOf(tree).map((k) => k.n)).toEqual(["b", "a"]);
    expect(ranges[0]![1]).toBeCloseTo(0.6, 12);
    expect(ranges[1]).toEqual([expect.closeTo(0.6, 12), expect.closeTo(1, 12)]);
  });

  it("finds a node's range and depth inside an ancestor", () => {
    const a = kidsOf(tree)[1]!;
    const a2 = kidsOf(a)[1]!;
    const p = placeWithin(tree, a2);
    expect(p.depth).toBe(2);
    expect(p.u0).toBeCloseTo(0.6 + 0.4 * 0.75, 12);
    expect(p.u1).toBeCloseTo(1, 12);
    expect(pathTo(a2).map((n) => n.n)).toEqual(["root", "a", "a2"]);
  });
});

describe("categories", () => {
  it("sorts files by extension and folders by what they hold", () => {
    const d = dir("home", [
      dir("Videos", [file("trip.mp4", 800), file("notes.txt", 10)]),
      dir(".cache", [file("thumb.png", 150)]),
      file("disk.iso", 40),
    ]);
    const b = breakdown(d);
    expect(b.video).toBe(800);
    expect(b.documents).toBe(10);
    expect(b.cache).toBe(150);
    expect(b.images).toBe(0);
    expect(b.archives).toBe(40);
    const videos = d.c!.find((c) => c.n === "Videos")!;
    expect(dominant(videos).category).toBe("video");
    expect(dominant(videos).share).toBeCloseTo(800 / 810, 12);
  });
});
