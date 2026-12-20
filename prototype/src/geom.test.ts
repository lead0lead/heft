import { describe, expect, it } from "vitest";
import {
  type C,
  IDENTITY,
  abs2,
  apply,
  compose,
  distance,
  geodesic,
  hyperbolicCircle,
  inverse,
  polar,
  rotation,
  translation,
} from "./geom";
import { STEP, type TreeNode, placeChildren, placeRoot } from "./layout";

const close = (p: C, q: C, eps = 1e-9) => {
  expect(p.x).toBeCloseTo(q.x, -Math.log10(eps));
  expect(p.y).toBeCloseTo(q.y, -Math.log10(eps));
};

const samples: C[] = [
  { x: 0, y: 0 },
  { x: 0.3, y: -0.2 },
  { x: -0.7, y: 0.5 },
  { x: 0.05, y: 0.9 },
];

describe("Möbius maps", () => {
  it("translation moves the origin to the given point", () => {
    close(apply(translation({ x: 0.4, y: -0.3 }), { x: 0, y: 0 }), { x: 0.4, y: -0.3 });
  });

  it("composing with the inverse gives the identity", () => {
    const m = compose(translation({ x: 0.6, y: 0.1 }), rotation(1.2));
    for (const z of samples) {
      close(apply(compose(m, inverse(m)), z), z);
      close(apply(compose(inverse(m), m), z), z);
    }
  });

  it("compose applies the right-hand map first", () => {
    const m = translation({ x: 0.5, y: 0 });
    const n = rotation(Math.PI / 2);
    for (const z of samples) close(apply(compose(m, n), z), apply(m, apply(n, z)));
  });

  it("preserves hyperbolic distance and keeps the unit circle", () => {
    const m = compose(translation({ x: -0.3, y: 0.7 }), rotation(-0.4));
    for (const p of samples) {
      for (const q of samples) {
        if (p === q) continue;
        expect(distance(apply(m, p), apply(m, q))).toBeCloseTo(distance(p, q), 9);
      }
    }
    expect(abs2(apply(m, polar(1, 2.1)))).toBeCloseTo(1, 12);
    close(apply(IDENTITY, samples[1]!), samples[1]!);
  });

  it("stays a valid disk map over a long chain of small moves", () => {
    // Like dragging for a long time: many small moves composed onto a view.
    let m = IDENTITY;
    let seed = 1;
    const random = () => ((seed = (seed * 16807) % 2147483647) / 2147483647) * 2 - 1;
    for (let i = 0; i < 100_000; i++) {
      const move = compose(translation({ x: 0.02 * random(), y: 0.02 * random() }), rotation(0.01 * random()));
      m = compose(move, m);
    }
    expect(abs2(m.a) - abs2(m.b)).toBeCloseTo(1, 9);
    for (const t of [0, 1.5, 3, 4.5]) expect(abs2(apply(m, polar(1, t)))).toBeCloseTo(1, 9);
    // No round-trip check: after a random walk this long the view is far from
    // the origin, where points crowd against the edge and lose precision.
    // The renderer avoids that by keeping the view relative to the focus.
  });
});

describe("circles and geodesics", () => {
  it("a hyperbolic circle's edge is at the right distance", () => {
    const p = { x: 0.5, y: 0.3 };
    const { center, r } = hyperbolicCircle(p, 0.4);
    for (const t of [0, 1, 2, 3, 4, 5]) {
      const edge = { x: center.x + r * Math.cos(t), y: center.y + r * Math.sin(t) };
      expect(distance(p, edge)).toBeCloseTo(0.4, 9);
    }
  });

  it("a geodesic arc meets the unit circle at right angles", () => {
    const g = geodesic({ x: 0.2, y: 0.5 }, { x: -0.6, y: 0.1 });
    if (g.kind !== "arc") throw new Error("expected an arc");
    // Orthogonal circles: |center|² = 1 + r².
    expect(abs2(g.center)).toBeCloseTo(1 + g.r * g.r, 9);
  });

  it("points on a line through the origin give a straight geodesic", () => {
    expect(geodesic({ x: 0.2, y: 0.2 }, { x: -0.5, y: -0.5 }).kind).toBe("line");
  });
});

function tree(sizes: number[]): TreeNode {
  return {
    n: "root",
    k: "d",
    s: sizes.reduce((a, b) => a + b, 0),
    a: 0,
    m: 0,
    c: sizes.map((s, i) => ({ n: `c${i}`, k: "f", s, a: s, m: 0 })),
  };
}

describe("wedge layout", () => {
  it("splits the wedge by size", () => {
    const root = tree([60, 30, 10]);
    placeRoot(root);
    placeChildren(root);
    const spans = root.c!.map((c) => c.span! / (2 * Math.PI));
    expect(spans[0]).toBeCloseTo(0.6, 12);
    expect(spans[1]).toBeCloseTo(0.3, 12);
    expect(spans[2]).toBeCloseTo(0.1, 12);
  });

  it("puts every child at the same distance from its parent", () => {
    const root = tree([5, 4, 3, 2, 1]);
    placeRoot(root);
    placeChildren(root);
    for (const child of root.c!) {
      const q = apply(child.toParent!, { x: 0, y: 0 });
      expect(distance({ x: 0, y: 0 }, q)).toBeCloseTo(STEP, 9);
    }
  });

  it("a child's wedge points away from its parent and is wider than its share", () => {
    const root = tree([70, 20, 10]);
    placeRoot(root);
    placeChildren(root);
    for (const child of root.c!) {
      const width = child.hi! - child.lo!;
      expect(width).toBeGreaterThan(child.span!);
      expect(width).toBeLessThan(2 * Math.PI);
      // The direction back to the parent lies outside the wedge.
      const back = apply(inverse(child.toParent!), { x: 0, y: 0 });
      const backAngle = Math.atan2(back.y, back.x);
      const inside = (((backAngle - child.lo!) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
      expect(inside).toBeGreaterThan(width);
    }
  });

  it("gives a tiny share a tiny wedge, not a wrapped-around one", () => {
    const root = tree([1e15, 1]);
    placeRoot(root);
    placeChildren(root);
    const tiny = root.c![1]!;
    expect(tiny.hi! - tiny.lo!).toBeLessThan(1e-6);
  });
});
