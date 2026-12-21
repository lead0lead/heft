import { describe, expect, it } from "vitest";
import { type Disk, type Polar, Projector, distance, follow, project, towards, unproject, visibleSpread, wedgeDistance } from "./hyper";
import { type TreeNode, kidsOf, locate, placeKids, placeRoot } from "./layout";
import { tuning } from "./tuning";

const radius = (z: Disk) => Math.hypot(z.x, z.y);

describe("projection", () => {
  const cameras: Polar[] = [
    { rho: 0, theta: 0 },
    { rho: 1.3, theta: 2 },
    { rho: 12, theta: -0.7 },
    { rho: 28, theta: 3.1 },
  ];

  it("puts the camera in the center", () => {
    for (const c of cameras) {
      const z = project(c, c);
      expect(radius(z)).toBeLessThan(1e-9);
    }
  });

  it("shows a point at disk radius tanh(d/2) for its distance d from the camera", () => {
    for (const c of cameras) {
      for (const [dr, dt] of [
        [0.5, 0],
        [-1, 0.01],
        [2, -1e-6],
        [0.3, 1e-9],
      ] as const) {
        const p = { rho: c.rho + dr, theta: c.theta + dt };
        expect(radius(project(p, c))).toBeCloseTo(Math.tanh(distance(p, c) / 2), 9);
      }
    }
  });

  it("keeps precision 28 units from the root", () => {
    // Two points 0.5 apart along a ring, far out: the naive matrix version
    // gets this wrong by orders of magnitude.
    const c = { rho: 28, theta: 1 };
    const dt = 0.5 / Math.sinh(28);
    const z = project({ rho: 28, theta: 1 + dt }, c);
    expect(radius(z)).toBeCloseTo(Math.tanh(distance({ rho: 28, theta: 1 + dt }, c) / 2), 9);
    expect(distance({ rho: 28, theta: 1 + dt }, c)).toBeGreaterThan(0.49);
  });

  it("unproject undoes project", () => {
    for (const c of cameras) {
      for (const z of [
        { x: 0.1, y: -0.2 },
        { x: -0.6, y: 0.3 },
        { x: 0, y: 0.9 },
      ]) {
        const back = project(unproject(z, c), c);
        // Far out, angles only resolve so finely (see hyper.ts).
        const digits = c.rho > 20 ? 3 : 9;
        expect(back.x).toBeCloseTo(z.x, digits);
        expect(back.y).toBeCloseTo(z.y, digits);
      }
    }
  });

  it("keeps north up: the root lies in the same screen direction however far you go", () => {
    for (const rho of [1, 5, 20]) {
      const z = project({ rho: 0, theta: 0 }, { rho, theta: Math.PI / 2 });
      // Camera straight "down" the screen (θ = π/2), so the root is straight up.
      expect(z.x).toBeCloseTo(0, 9);
      expect(z.y).toBeLessThan(0);
    }
  });
});

describe("projector", () => {
  const TOLERANCE_PX = 0.35;
  const c = { rho: 6, theta: 2.5 };
  const P = new Projector(c, 100, 50, 300);
  const onScreen = (p: Polar) => {
    const z = project(p, c);
    return [100 + z.x * 300, 50 + z.y * 300];
  };

  it("screen matches project", () => {
    for (const p of [{ rho: 6.4, theta: 2.3 }, { rho: 1, theta: -1 }, { rho: 30, theta: 2.5 }]) {
      const [x, y] = P.screen(p.rho, p.theta);
      const [ex, ey] = onScreen(p);
      expect(x).toBeCloseTo(ex!, 9);
      expect(y).toBeCloseTo(ey!, 9);
    }
  });

  it("follows a ring that wraps around the camera to within a pixel", () => {
    // A full ring just outside the camera: huge on one side, tiny on the other.
    const out: number[] = [];
    P.arc(6.3, 0, 2 * Math.PI, out);
    expect(out.length / 2).toBeLessThan(2000);
    // Every stretch between consecutive points stays close to the true arc.
    for (let i = 0; i + 3 < out.length; i += 2) {
      const [x0, y0, x1, y1] = [out[i]!, out[i + 1]!, out[i + 2]!, out[i + 3]!];
      // Find the arc point nearest the chord's midpoint by brute force.
      const mx = (x0 + x1) / 2;
      const my = (y0 + y1) / 2;
      // Coarse search, then a fine one around the best coarse sample (near
      // the camera, neighbouring coarse samples are pixels apart).
      const dist = (t: number) => {
        const [x, y] = P.screen(6.3, t);
        return Math.hypot(x - mx, y - my);
      };
      const n = 20_000;
      let bestK = 0;
      for (let k = 0; k <= n; k++) if (dist((2 * Math.PI * k) / n) < dist((2 * Math.PI * bestK) / n)) bestK = k;
      let best = Infinity;
      for (let j = -1000; j <= 1000; j++) best = Math.min(best, dist((2 * Math.PI * (bestK + j / 1000)) / n));
      expect(best).toBeLessThan(TOLERANCE_PX * 1.5);
    }
  });

  it("includes an arc's ends and leaves a radial line's ends out", () => {
    const arc: number[] = [];
    P.arc(6.4, 2.3, 2.7, arc);
    expect(arc[0]).toBeCloseTo(P.screen(6.4, 2.3)[0], 9);
    expect(arc.at(-2)).toBeCloseTo(P.screen(6.4, 2.7)[0], 9);
    const radial: number[] = [];
    P.radial(2.7, 6.4, 5, radial);
    expect(radial[0]).not.toBeCloseTo(P.screen(6.4, 2.7)[0], 6);
  });
});

describe("gestures", () => {
  it("a drag brings what was under the pointer to where the pointer is", () => {
    const c = { rho: 3, theta: 0.4 };
    const from = { x: 0.2, y: -0.1 };
    const to = { x: 0.35, y: 0.05 };
    const grabbed = unproject(from, c);
    const moved = follow(grabbed, from, to, c);
    const now = project(grabbed, moved);
    expect(now.x).toBeCloseTo(to.x, 9);
    expect(now.y).toBeCloseTo(to.y, 9);
  });

  it("a glide moves along the geodesic at an even pace", () => {
    const w = { x: 0.6, y: 0.2 };
    const half = towards(w, 0.5);
    const d = (z: Disk) => 2 * Math.atanh(radius(z));
    expect(d(half)).toBeCloseTo(d(w) / 2, 12);
    expect(half.y / half.x).toBeCloseTo(w.y / w.x, 12);
  });
});

describe("cell distance", () => {
  it("equals the distance to the nearest point of the cell", () => {
    // Brute force over a fine grid of the cell.
    const cases: [Polar, number, number, number, number][] = [
      [{ rho: 4, theta: 1 }, 1.1, 1.3, 3, 5],
      [{ rho: 4, theta: 1 }, 1.5, 2.5, 0.5, 2],
      [{ rho: 0.5, theta: 3 }, 0.2, 0.6, 1, 6],
      [{ rho: 9, theta: 0.001 }, 0.0012, 0.0013, 7, 8.5],
      [{ rho: 6, theta: 2 }, 1.9, 2.1, 2, 3],
    ];
    for (const [c, t0, t1, r0, r1] of cases) {
      let best = Infinity;
      for (let i = 0; i <= 400; i++) {
        for (let j = 0; j <= 400; j++) {
          const p = { rho: r0 + ((r1 - r0) * i) / 400, theta: t0 + ((t1 - t0) * j) / 400 };
          best = Math.min(best, distance(c, p));
        }
      }
      expect(wedgeDistance(c, t0, t1, r0, r1)).toBeCloseTo(best, 2);
    }
  });
});

describe("visible spread", () => {
  it("separates the angles within reach from those beyond", () => {
    for (const [c, rho0] of [
      [{ rho: 4, theta: 1 }, 5],
      [{ rho: 9, theta: -2 }, 8.5],
      [{ rho: 0.5, theta: 0 }, 3],
    ] as const) {
      const spread = visibleSpread(c, rho0, 6);
      for (let g = 0.001; g < Math.PI; g *= 1.3) {
        const near = wedgeDistance(c, c.theta + g, c.theta + g, rho0) <= 6;
        if (g < spread - 1e-9) expect(near).toBe(true);
        if (g > spread + 1e-9) expect(near).toBe(false);
      }
    }
  });
});

describe("map layout", () => {
  const file = (n: string, s: number): TreeNode => ({ n, k: "f", s, a: s, m: 0 });
  const tree: TreeNode = {
    n: "root",
    k: "d",
    s: 100,
    a: 0,
    m: 0,
    c: [
      { n: "big", k: "d", s: 70, a: 0, m: 0, c: [file("x", 60), file("y", 10)] },
      file("mid", 25),
      file("small", 5),
    ],
  };
  placeRoot(tree);
  placeKids(tree);

  it("cells split their parent's angle and start where it ends", () => {
    const [big, mid, small] = kidsOf(tree);
    expect(big!.t1! - big!.t0!).toBeCloseTo(0.7 * 2 * Math.PI, 12);
    expect(mid!.t0).toBeCloseTo(big!.t1!, 12);
    for (const k of kidsOf(tree)) expect(k.r0).toBe(tree.r1);
    // A smaller share reaches further out before it's wide enough.
    expect(small!.r1!).toBeGreaterThan(mid!.r1!);
    expect((small!.t1! - small!.t0!) * Math.sinh(small!.r1!)).toBeCloseTo(tuning.cellWidth, 9);
  });

  it("locate finds the deepest cell at a point", () => {
    const big = kidsOf(tree)[0]!;
    placeKids(big);
    const y = kidsOf(big)[1]!;
    const mid = (y.t0! + y.t1!) / 2;
    expect(locate(tree, { rho: (y.r0! + y.r1!) / 2, theta: mid })).toBe(y);
    expect(locate(tree, { rho: (big.r0! + big.r1!) / 2, theta: mid })).toBe(big);
    expect(locate(tree, { rho: 0.1, theta: 2 })).toBe(tree);
  });
});
