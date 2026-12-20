import { CATEGORIES, breakdown, dominant } from "./categories";
import { formatBytes } from "./format";
import { type Disk, ORIGIN, type Polar, distance, follow, project, towards, unproject } from "./hyper";
import { type ScanDocument, type TreeNode, anchorOf, clearLayout, locate, pathTo, placeRoot } from "./layout";
import { MapView } from "./map";
import { createTuningPanel } from "./tune";
import { easings, tuning } from "./tuning";

const canvas = document.getElementById("disk") as HTMLCanvasElement;
const pathBar = document.getElementById("path")!;
const statsBar = document.getElementById("stats")!;
const tip = document.getElementById("tip")!;
const legend = document.getElementById("breakdown")!;
const map = new MapView(canvas);

let root: TreeNode | undefined;
/** The world point in the middle of the disk. */
let camera: Polar = ORIGIN;
/** The cell under the camera, which the path and the breakdown describe. */
let current: TreeNode | undefined;
let hovered: TreeNode | undefined;
let frameTimes: number[] = [];
const history: TreeNode[] = [];

/** A glide toward a disk point `to`, as seen from where it started. */
let glide: { from: Polar; to: Disk; start: number; duration: number } | undefined;
let drag: { last: Disk; lastTime: number; startX: number; startY: number; moved: boolean; velocity: Disk } | undefined;
/** Disk units per millisecond the content keeps moving after a throw. */
let fling: Disk | undefined;
let lastFrame = 0;

function load(doc: ScanDocument) {
  root = doc.tree;
  placeRoot(root);
  history.length = 0;
  glide = undefined;
  fling = undefined;
  current = undefined;
  setCamera(ORIGIN);
}

/** Moves the camera, without letting it drift off past the outermost cells. */
function setCamera(c: Polar) {
  if (!root) return;
  const under = locate(root, c);
  const limit = under.r1! + 1;
  if (c.rho > limit) c = { rho: limit, theta: c.theta };
  camera = c;
  if (under !== current) {
    current = under;
    updatePath();
    updateLegend();
  }
  redraw();
}

function goTo(node: TreeNode, remember = true) {
  if (remember && current && current !== node) history.push(current);
  fling = undefined;
  const target = anchorOf(node);
  const to = project(target, camera);
  const units = distance(camera, target);
  glide = {
    from: camera,
    to,
    start: performance.now(),
    duration: Math.min(tuning.glideMax, tuning.glideBase + tuning.glidePerUnit * units),
  };
  redraw();
}

function updatePath() {
  if (!current) return;
  pathBar.replaceChildren();
  for (const n of pathTo(current)) {
    if (n === current) {
      pathBar.append(`${n.n}  ${formatBytes(n.s)}`);
      break;
    }
    const button = document.createElement("button");
    button.textContent = n.n;
    button.onclick = () => goTo(n);
    pathBar.append(button, " / ");
  }
}

function updateLegend() {
  if (!current) return;
  const folder = current.k === "d" || current.k === "g" || !current.parent ? current : current.parent;
  const b = breakdown(folder);
  const total = CATEGORIES.reduce((sum, c) => sum + b[c.id], 0);
  const title = document.createElement("strong");
  title.textContent = `${folder.n} · ${formatBytes(folder.s)}`;
  const bar = document.createElement("div");
  bar.className = "bar";
  const rows = document.createElement("div");
  rows.className = "rows";
  for (const c of CATEGORIES) {
    const bytes = b[c.id];
    if (total === 0 || bytes / total < 0.001) continue;
    const segment = document.createElement("span");
    segment.style.background = c.color;
    segment.style.flexGrow = String(bytes);
    bar.append(segment);
    const row = document.createElement("div");
    const dot = document.createElement("i");
    dot.style.background = c.color;
    const label = Object.assign(document.createElement("span"), { textContent: c.label });
    const value = Object.assign(document.createElement("b"), { textContent: formatBytes(bytes) });
    const share = Object.assign(document.createElement("em"), { textContent: `${Math.round((100 * bytes) / total)}%` });
    row.append(dot, label, value, share);
    rows.append(row);
  }
  legend.replaceChildren(title, bar, rows);
}

let pending = false;
function redraw() {
  if (pending) return;
  pending = true;
  requestAnimationFrame(draw);
}

function draw(now: number) {
  pending = false;
  if (!root) return;
  const dt = lastFrame ? Math.min(now - lastFrame, 50) : 16.7;
  lastFrame = now;
  if (glide) {
    const { from, to, start, duration } = glide;
    const t = Math.min(1, (now - start) / duration);
    if (t >= 1) glide = undefined;
    setCamera(unproject(towards(to, easings[tuning.easing](t)), from));
  }
  if (fling) {
    setCamera(unproject({ x: -fling.x * dt, y: -fling.y * dt }, camera));
    fling = { x: fling.x * tuning.friction ** (dt / 16.7), y: fling.y * tuning.friction ** (dt / 16.7) };
    if (Math.hypot(fling.x, fling.y) * 16.7 < 0.0003) fling = undefined;
  }
  const start = performance.now();
  const cells = map.draw(root, camera, current, drag?.moved || glide ? undefined : hovered);
  frameTimes.push(performance.now() - start);
  if (frameTimes.length > 60) frameTimes.shift();
  const avg = frameTimes.reduce((a, b) => a + b, 0) / frameTimes.length;
  statsBar.textContent = `${cells} cells · ${avg.toFixed(1)} ms/frame`;
  if (glide || fling) redraw();
  else lastFrame = 0;
}

const pct = (share: number) => `${(share * 100).toFixed(share < 0.01 ? 2 : share < 0.1 ? 1 : 0)}%`;

function showTip(node: TreeNode | undefined, x: number, y: number) {
  if (!node) {
    tip.hidden = true;
    return;
  }
  const lines: string[] = [];
  let size = formatBytes(node.s);
  if (node.parent && node.parent.s > 0) size += ` · ${pct(node.s / node.parent.s)} of ${node.parent.n}`;
  lines.push(size);
  if ((node.k === "d" || node.k === "g") && node.f !== undefined) lines.push(`${node.f.toLocaleString("en")} files`);
  if (node.s > 0 && (node.k === "d" || node.k === "g")) {
    const d = dominant(node);
    const label = CATEGORIES.find((c) => c.id === d.category)!.label.toLowerCase();
    lines.push(d.share > 0.95 ? `All ${label}` : `Mostly ${label} (${pct(d.share)})`);
  }
  if (node.k === "g") lines.push("Grouped because each is small; they're further out.");
  if (node.x) lines.push("Another drive, not scanned");
  if (node.u) lines.push("Some contents couldn't be read");
  const title = Object.assign(document.createElement("strong"), { textContent: node.n });
  tip.replaceChildren(title, ...lines.map((l) => Object.assign(document.createElement("div"), { textContent: l })));
  tip.hidden = false;
  tip.style.left = `${Math.min(x + 14, window.innerWidth - tip.offsetWidth - 8)}px`;
  tip.style.top = `${y + 16}px`;
}

const inside = (z: Disk, r = 0.97) => z.x * z.x + z.y * z.y < r * r;

canvas.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  canvas.setPointerCapture(e.pointerId);
  const z = map.toDisk(e.offsetX, e.offsetY);
  drag = { last: z, lastTime: e.timeStamp, startX: e.offsetX, startY: e.offsetY, moved: false, velocity: { x: 0, y: 0 } };
  glide = undefined;
  fling = undefined;
});

canvas.addEventListener("pointermove", (e) => {
  if (!root) return;
  if (!drag) {
    const hit = map.hitTest(root, camera, e.offsetX, e.offsetY);
    if (hit !== hovered) {
      hovered = hit;
      redraw();
    }
    canvas.style.cursor = hit ? "pointer" : "default";
    showTip(hit, e.clientX, e.clientY);
    return;
  }
  if (!drag.moved && Math.hypot(e.offsetX - drag.startX, e.offsetY - drag.startY) < 4) return;
  if (!drag.moved) {
    drag.moved = true;
    canvas.style.cursor = "grabbing";
    hovered = undefined;
    tip.hidden = true;
  }
  const z = map.toDisk(e.offsetX, e.offsetY);
  if (inside(drag.last) && inside(z)) {
    setCamera(follow(unproject(drag.last, camera), drag.last, z, camera));
    const dt = Math.max(e.timeStamp - drag.lastTime, 1);
    const v = { x: (z.x - drag.last.x) / dt, y: (z.y - drag.last.y) / dt };
    // Smoothed, so one jittery event doesn't decide the throw.
    drag.velocity = { x: 0.6 * v.x + 0.4 * drag.velocity.x, y: 0.6 * v.y + 0.4 * drag.velocity.y };
  }
  drag.last = z;
  drag.lastTime = e.timeStamp;
});

canvas.addEventListener("pointerup", (e) => {
  if (!drag || !root) return;
  const ended = drag;
  drag = undefined;
  canvas.style.cursor = "default";
  if (ended.moved) {
    // A pause before letting go means "put it here", not "throw it".
    const recent = e.timeStamp - ended.lastTime < 60;
    if (tuning.fling && recent && Math.hypot(ended.velocity.x, ended.velocity.y) * 16.7 > 0.003) {
      fling = ended.velocity;
      redraw();
    }
    return;
  }
  const hit = map.hitTest(root, camera, e.offsetX, e.offsetY);
  if (hit) goTo(hit);
});

canvas.addEventListener("pointerleave", () => {
  if (drag) return;
  hovered = undefined;
  tip.hidden = true;
  redraw();
});

function back() {
  const previous = history.pop();
  if (previous) goTo(previous, false);
}

window.addEventListener("keydown", (e) => {
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
  if ((e.key === "Backspace" || e.key === "ArrowUp") && current?.parent) goTo(current.parent);
  if (e.key === "ArrowLeft" && e.altKey) back();
  if (e.key === "Home" && root) goTo(root);
  if (e.key === "t") tuningPanel.hidden = !tuningPanel.hidden;
});
window.addEventListener("mouseup", (e) => {
  if (e.button === 3) back();
});

/** After layout values change, the map is rebuilt from scratch, viewed from the root. */
function relayout() {
  if (!root) return;
  clearLayout(root);
  placeRoot(root);
  glide = undefined;
  fling = undefined;
  current = undefined;
  history.length = 0;
  setCamera(camera.rho > 0 ? ORIGIN : camera);
}

const tuningPanel = createTuningPanel(document.getElementById("tuning")!, (key) => {
  const layoutKeys = ["rootRadius", "cellWidth", "minDepth", "maxDepth", "minShare"];
  if (layoutKeys.includes(key)) relayout();
  else redraw();
});

window.addEventListener("resize", () => {
  map.resize();
  redraw();
});
window.addEventListener("dragover", (e) => e.preventDefault());
window.addEventListener("drop", async (e) => {
  e.preventDefault();
  const file = e.dataTransfer?.files[0];
  if (file) load(JSON.parse(await file.text()));
});

map.resize();
const data = new URLSearchParams(location.search).get("data") ?? "fixture.json";
fetch(`/${data}`)
  .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status}`))))
  .then(load)
  .catch(() => {
    statsBar.textContent = `No ${data}; run \`npm run fixture\` or drop a scan.`;
  });
