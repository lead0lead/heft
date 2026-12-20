import { abs2, compose, scale } from "./geom";
import { type ScanDocument, type TreeNode, pathTo, placeRoot } from "./layout";
import { ListPanel } from "./panel";
import { Renderer, formatBytes } from "./render";
import {
  CENTERED,
  type View,
  between,
  fromMobius,
  parentUpTurn,
  shortestTurn,
  slide,
  toMobius,
  travel,
} from "./view";

const canvas = document.getElementById("disk") as HTMLCanvasElement;
const pathBar = document.getElementById("path")!;
const statsBar = document.getElementById("stats")!;
const tip = document.getElementById("tip")!;
const renderer = new Renderer(canvas);
const panel = new ListPanel(document.getElementById("list")!);
panel.onClose = () => {
  document.body.classList.remove("with-list");
  renderer.resize();
  redraw();
};

function openList(group: TreeNode) {
  panel.open(group);
  document.body.classList.add("with-list");
  renderer.resize();
  redraw();
}

// The frame the view is computed from. It follows the user's selection,
// but while dragging it moves to whatever is nearest the center.
let focus: TreeNode | undefined;
let selected: TreeNode | undefined;
let view: View = CENTERED;
let hovered: TreeNode | undefined;
let spinning = false;
let frameTimes: number[] = [];
const history: TreeNode[] = [];

interface Animation {
  from: View;
  to: View;
  start: number;
  duration: number;
}
let animation: Animation | undefined;

interface Drag {
  startX: number;
  startY: number;
  last: { x: number; y: number };
  moved: boolean;
}
let drag: Drag | undefined;

function load(doc: ScanDocument) {
  placeRoot(doc.tree);
  focus = doc.tree;
  selected = doc.tree;
  view = CENTERED;
  history.length = 0;
  if (panel.group) panel.close();
  updatePath();
  redraw();
}

/** Glides `node` to the center with its parent above it. */
function goTo(node: TreeNode, remember = true) {
  if (!focus || !selected || node === selected) return;
  if (remember) history.push(selected);
  const drawn = renderer.drawn.find((d) => d.node === node);
  focus = node;
  selected = node;
  // Not on screen (a far ancestor picked from the path): appear in place.
  view = drawn ? fromMobius(drawn.toView) : { p: { x: 0, y: 0 }, turn: parentUpTurn(node) };
  updatePath();
  animateTo({ p: { x: 0, y: 0 }, turn: parentUpTurn(node) });
}

function animateTo(to: View) {
  const turn = Math.abs(shortestTurn(view.turn, to.turn));
  const duration = Math.min(700, 260 + 110 * travel(view, to) + 120 * (turn / Math.PI));
  animation = { from: view, to, start: performance.now(), duration };
  redraw();
}

const easeInOut = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);

function updatePath() {
  if (!focus) return;
  pathBar.replaceChildren();
  for (const n of pathTo(focus)) {
    if (n === focus) {
      pathBar.append(n.n);
      break;
    }
    const button = document.createElement("button");
    button.textContent = n.n;
    button.onclick = () => goTo(n);
    pathBar.append(button, " / ");
  }
  pathBar.append(`  ${formatBytes(focus.s)}`);
}

let pending = false;
function redraw() {
  if (pending) return;
  pending = true;
  requestAnimationFrame(frame);
}

function frame(now: number) {
  pending = false;
  if (!focus) return;
  if (animation) {
    const t = Math.min(1, (now - animation.start) / animation.duration);
    view = between(animation.from, animation.to, easeInOut(t));
    if (t >= 1) animation = undefined;
  }
  if (spinning) view = { ...view, turn: view.turn + 0.004 };

  const stats = renderer.draw(focus, toMobius(view), selected ?? focus, hovered, panel.group);

  // While dragging, whatever is nearest the center becomes the focus, so
  // the view never drifts far from it and precision holds.
  if (drag?.moved) {
    const nearest = renderer.nearestToCenter();
    if (nearest && nearest.node !== focus) {
      focus = nearest.node;
      view = fromMobius(nearest.toView);
      updatePath();
    }
  }

  frameTimes.push(stats.ms);
  if (frameTimes.length > 60) frameTimes.shift();
  const avg = frameTimes.reduce((a, b) => a + b, 0) / frameTimes.length;
  statsBar.textContent = `${stats.nodes} nodes · ${avg.toFixed(1)} ms/frame`;
  if (animation || spinning) redraw();
}

function showTip(node: TreeNode | undefined, x: number, y: number) {
  if (!node) {
    tip.hidden = true;
    return;
  }
  const lines: string[] = [];
  const share = node.parent && node.parent.s > 0 ? node.s / node.parent.s : undefined;
  let detail = formatBytes(node.s);
  if (share !== undefined) detail += ` · ${(share * 100).toFixed(share < 0.01 ? 2 : 0)}% of ${node.parent!.n}`;
  lines.push(detail);
  if (node.k === "d" && node.f !== undefined) lines.push(`${node.f.toLocaleString("en")} files`);
  if (node.k === "g") lines.push("Too small to show one by one. Click for a list.");
  if (node.x) lines.push("Another drive, not scanned");
  if (node.u) lines.push("Some contents couldn't be read");

  const title = document.createElement("strong");
  title.textContent = node.k === "g" ? `+${node.n}` : node.n;
  tip.replaceChildren(title, ...lines.map((l) => Object.assign(document.createElement("div"), { textContent: l })));
  tip.hidden = false;
  const w = tip.offsetWidth;
  tip.style.left = `${Math.min(x + 14, window.innerWidth - w - 8)}px`;
  tip.style.top = `${y + 16}px`;
}

canvas.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  canvas.setPointerCapture(e.pointerId);
  drag = { startX: e.offsetX, startY: e.offsetY, last: { x: e.offsetX, y: e.offsetY }, moved: false };
  if (animation) {
    animation = undefined;
  }
});

canvas.addEventListener("pointermove", (e) => {
  if (!drag) {
    const hit = renderer.hitTest(e.offsetX, e.offsetY)?.node;
    if (hit !== hovered) {
      hovered = hit;
      redraw();
    }
    showTip(hit, e.clientX, e.clientY);
    return;
  }
  if (!drag.moved && Math.hypot(e.offsetX - drag.startX, e.offsetY - drag.startY) < 4) return;
  drag.moved = true;
  hovered = undefined;
  tip.hidden = true;
  const from = clampToDisk(renderer.toDisk(drag.last.x, drag.last.y));
  const to = clampToDisk(renderer.toDisk(e.offsetX, e.offsetY));
  view = fromMobius(compose(slide(from, to), toMobius(view)));
  drag.last = { x: e.offsetX, y: e.offsetY };
  redraw();
});

canvas.addEventListener("pointerup", (e) => {
  if (!drag) return;
  const wasDrag = drag.moved;
  drag = undefined;
  if (wasDrag) {
    // Where the drag ended becomes the selection. Settle by turning about
    // it until its parent is above it again.
    if (focus !== selected) {
      if (selected) history.push(selected);
      selected = focus;
    }
    animateTo({ p: view.p, turn: parentUpTurn(focus!) });
    return;
  }
  const hit = renderer.hitTest(e.offsetX, e.offsetY)?.node;
  if (hit?.k === "g") openList(hit);
  else if (hit) goTo(hit);
});

canvas.addEventListener("pointerleave", () => {
  if (drag) return;
  hovered = undefined;
  tip.hidden = true;
  redraw();
});

/** Keeps drag points off the rim, where a tiny move would be a huge jump. */
function clampToDisk(p: { x: number; y: number }) {
  const max = 0.97;
  const r2 = abs2(p);
  return r2 > max * max ? scale(p, max / Math.sqrt(r2)) : p;
}

function back() {
  const previous = history.pop();
  if (previous) goTo(previous, false);
}

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && panel.group) panel.close();
  if (e.key === "Backspace" && selected?.parent) goTo(selected.parent);
  if (e.key === "ArrowLeft" && e.altKey) back();
  if (e.key === "r") {
    spinning = !spinning;
    frameTimes = [];
    redraw();
  }
});
window.addEventListener("mouseup", (e) => {
  if (e.button === 3) back();
});

window.addEventListener("resize", () => {
  renderer.resize();
  redraw();
});
window.addEventListener("dragover", (e) => e.preventDefault());
window.addEventListener("drop", async (e) => {
  e.preventDefault();
  const file = e.dataTransfer?.files[0];
  if (file) load(JSON.parse(await file.text()));
});

renderer.resize();
const data = new URLSearchParams(location.search).get("data") ?? "fixture.json";
fetch(`/${data}`)
  .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status}`))))
  .then(load)
  .catch(() => {
    statsBar.textContent = `No ${data}; run \`npm run fixture\` or drop a scan.`;
  });
