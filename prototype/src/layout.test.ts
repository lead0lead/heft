import { describe, expect, it } from "vitest";
import { breakdown, dominant } from "./categories";
import { type TreeNode, findByNames, kidRanges, kidsOf, pathTo, removeNode, replaceContents, restoreNode } from "./layout";

const file = (n: string, s: number): TreeNode => ({ n, k: "f", s, a: s, m: 0 });

function dir(n: string, c: TreeNode[]): TreeNode {
  const sorted = [...c].sort((a, b) => b.s - a.s);
  return { n, k: "d", s: sorted.reduce((t, x) => t + x.s, 0), a: 0, f: 0, m: 0, c: sorted };
}

describe("kids", () => {
  it("are the folder's children, largest first, linked back to it", () => {
    const d = dir("d", [file("small", 1), file("big", 900), file("mid", 70)]);
    expect(kidsOf(d).map((k) => k.n)).toEqual(["big", "mid", "small"]);
    expect(kidsOf(d).every((k) => k.parent === d)).toBe(true);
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

  it("knows the path from the root", () => {
    const a = kidsOf(tree)[1]!;
    const a2 = kidsOf(a)[1]!;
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

describe("changing the tree", () => {
  const build = () =>
    dir("root", [dir("a", [file("a1", 30), file("a2", 10)]), dir("b", [file("b1", 50)])]);

  it("removing and restoring an item updates every folder above it", () => {
    const root = dir("root", [dir("a", [file("a1", 60), file("a2", 10)]), dir("b", [file("b1", 50)])]);
    root.f = 3;
    for (const d of root.c!) d.f = d.c!.length;
    kidsOf(root).forEach((k) => kidsOf(k));
    expect(root.c!.map((c) => c.n)).toEqual(["a", "b"]);
    const a = root.c![0]!;
    const a1 = a.c![0]!;
    removeNode(a1);
    expect(a.s).toBe(10);
    expect(root.s).toBe(60);
    expect(root.f).toBe(2);
    // a is now smaller than b, so b comes first.
    expect(root.c!.map((c) => c.n)).toEqual(["b", "a"]);
    restoreNode(a1);
    expect(root.s).toBe(120);
    expect(root.f).toBe(3);
    expect(a.c!.map((c) => c.n)).toEqual(["a1", "a2"]);
    expect(root.c!.map((c) => c.n)).toEqual(["a", "b"]);
  });

  it("a rescan takes the fresh contents and corrects the totals above", () => {
    const root = build();
    kidsOf(root).forEach((k) => kidsOf(k));
    const b = root.c!.find((c) => c.n === "b")!;
    replaceContents(b, dir("b", [file("b1", 50), file("b2", 120)]));
    expect(b.s).toBe(170);
    expect(root.s).toBe(210);
    expect(root.c![0]).toBe(b);
    expect(findByNames(root, ["b", "b2"]).n).toBe("b2");
    expect(findByNames(root, ["b", "gone"]).n).toBe("b");
  });
});
