import { type Breakdown, CATEGORIES, breakdown, dominant } from "./categories";
import { colorOf } from "./colors";
import { formatBytes } from "./format";
import { type Disk, ORIGIN, type Polar, distance, follow, project, towards, unproject } from "./hyper";
import { type ScanDocument, type TreeNode, anchorOf, clearLayout, kidsOf, locate, pathTo, placeRoot } from "./layout";
import { MapView } from "./map";
import { type Place, PickerView, arrange } from "./picker";
import { onThemeChange } from "./theme";
import { createTuningPanel } from "./tune";
import { easings, tuning } from "./tuning";

const canvas = document.getElementById("disk") as HTMLCanvasElement;
const pathBar = document.getElementById("path")!;
const statsBar = document.getElementById("stats")!;
const tip = document.getElementById("tip")!;
const legend = document.getElementById("breakdown")!;
const map = new MapView(canvas);
const picker = new PickerView(canvas);
const params = new URLSearchParams(location.search);
/** Live mode scans this machine through the dev server instead of showing the fixture. */
const live = params.has("live");

/** Which world is on screen: a disk's map, or the picker with all disks. */
let scene: "map" | "picker" = "map";
let places: Place[] = [];
/** The place whose map is shown (or was, before the picker opened). */
let place: Place | undefined;

let root: TreeNode | undefined;
/** The world point in the middle of the disk, in the map. */
let camera: Polar = ORIGIN;
/** The cell under the camera, which the path and the breakdown describe. */
let current: TreeNode | undefined;
let hovered: TreeNode | undefined;
let pickerCamera: Polar = ORIGIN;
let pickerHovered: Place | undefined;
let frameTimes: number[] = [];
const history: TreeNode[] = [];

/** A glide of the camera on screen toward disk point `to`, as seen from where it started. */
let glide: { from: Polar; to: Disk; start: number; duration: number; done?: () => void } | undefined;
let drag: { last: Disk; lastTime: number; startX: number; startY: number; moved: boolean; velocity: Disk } | undefined;
/** Disk units per millisecond the content keeps moving after a throw. */
let fling: Disk | undefined;
/** The map fading in or out over the picker, while switching between them. */
let fade: { start: number; from: number; to: number; done: () => void } | undefined;
const FADE_MS = 260;
let lastFrame = 0;

const cameraNow = () => (scene === "map" ? camera : pickerCamera);
const moveCamera = (c: Polar) => (scene === "map" ? setCamera(c) : setPickerCamera(c));

function load(doc: ScanDocument) {
  const disks = doc.disks ?? [];
  const list: Omit<Place, "at">[] = [];
  // The scanned folder is a place of its own unless it's a whole disk.
  if (!disks.some((d) => d.mount === doc.root)) {
    const isHome = /^\/home\/[^/]+$/.test(doc.root) || doc.root === "/root";
    list.push({ name: isHome ? "Home" : (doc.root.split("/").pop() ?? doc.root), path: doc.root, tree: doc.tree });
  }
  for (const d of disks) {
    list.push({ name: d.name, path: d.mount, total: d.total, used: d.used, tree: d.mount === doc.root ? doc.tree : undefined });
  }
  places = arrange(list);
  history.length = 0;
  show(places.find((p) => p.tree === doc.tree)!, false);
}

/** Puts a place's map on screen, centered on its root; fading in over the picker if it's open. */
function show(p: Place, fadeIn = true) {
  place = p;
  root = p.tree!;
  map.rootName = p.name;
  if (root.r1 === undefined) placeRoot(root);
  glide = undefined;
  fling = undefined;
  current = undefined;
  hovered = undefined;
  history.length = 0;
  setCamera(ORIGIN);
  if (!fadeIn) {
    scene = "map";
    updatePath();
    return;
  }
  fade = {
    start: performance.now(),
    from: 0,
    to: 1,
    done: () => {
      scene = "map";
      updatePath();
      updateLegend();
    },
  };
  redraw();
}

/** Back out of the map to the picker: to the root first, then the rings fade and the view pulls back. */
function openPicker() {
  if (scene !== "map" || !place) return;
  if (distance(camera, ORIGIN) > 0.02) {
    glideTo(ORIGIN, openPicker);
    return;
  }
  // The map's root disc and this place's disc look the same from here.
  scene = "picker";
  pickerCamera = place.at;
  updatePath();
  fade = {
    start: performance.now(),
    from: 1,
    to: 0,
    done: () => glideTo(ORIGIN),
  };
  redraw();
}

function enterPlace(p: Place) {
  glideTo(p.at, () => {
    if (p.tree) {
      show(p);
    } else if (live) {
      p.status = "scanning";
      const ticker = setInterval(redraw, 400);
      fetch(`/api/scan?path=${encodeURIComponent(p.path)}`)
        .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status}`))))
        .then((doc: ScanDocument) => {
          p.tree = doc.tree;
          p.status = undefined;
          // Only open it if nobody has moved away meanwhile.
          if (scene === "picker" && distance(pickerCamera, p.at) < 0.05) show(p);
        })
        .catch(() => {
          p.status = "unavailable";
          p.problem = "Couldn't be scanned";
        })
        .finally(() => {
          clearInterval(ticker);
          redraw();
        });
    } else {
      p.status = "unavailable";
      p.problem = "Not in the sample data";
    }
    redraw();
  });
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
    if (scene === "map") {
      updatePath();
      updateLegend();
    }
  }
  redraw();
}

function setPickerCamera(c: Polar) {
  const limit = Math.max(...places.map((p) => p.at.rho)) + 1;
  pickerCamera = c.rho > limit ? { rho: limit, theta: c.theta } : c;
  updateLegend();
  redraw();
}

function glideTo(target: Polar, done?: () => void) {
  fling = undefined;
  const from = cameraNow();
  const units = distance(from, target);
  glide = {
    from,
    to: project(target, from),
    start: performance.now(),
    duration: Math.min(tuning.glideMax, tuning.glideBase + tuning.glidePerUnit * units),
    done,
  };
  redraw();
}

function goTo(node: TreeNode, remember = true) {
  if (remember && current && current !== node) history.push(current);
  glideTo(anchorOf(node));
}

function updatePath() {
  pathBar.replaceChildren();
  if (scene === "picker") {
    pathBar.append("This computer");
    return;
  }
  if (!current || !place) return;
  // The first step names the place and opens the picker.
  const here = document.createElement("button");
  here.className = "place";
  here.textContent = place.name;
  here.title = "Show all disks";
  here.onclick = openPicker;
  pathBar.append(here);
  for (const n of pathTo(current).slice(1)) {
    pathBar.append(" / ");
    if (n === current) {
      pathBar.append(n.n);
      break;
    }
    const button = document.createElement("button");
    button.textContent = n.n;
    button.onclick = () => goTo(n);
    pathBar.append(button);
  }
  pathBar.append(`  ${formatBytes(current.s)}`);
}

function updateLegend() {
  if (scene === "picker") {
    const p = pickerHovered ?? places.find((q) => distance(pickerCamera, q.at) < tuning.rootRadius);
    if (!p) {
      const disks = places.filter((q) => q.total);
      const total = disks.reduce((s, q) => s + q.total!, 0);
      const used = disks.reduce((s, q) => s + q.used!, 0);
      const count = disks.length === 1 ? "1 disk" : `${disks.length} disks`;
      renderLegend(`${count} · ${formatBytes(used)} of ${formatBytes(total)} used`);
      return;
    }
    const title = p.total ? `${p.name} · ${formatBytes(p.used!)} of ${formatBytes(p.total)}` : `${p.name} · ${formatBytes(p.tree?.s ?? 0)}`;
    renderLegend(title, p.tree && breakdown(p.tree), p.total && p.total - p.used!);
    return;
  }
  if (!current) return;
  const folder = current.k === "d" || !current.parent ? current : current.parent;
  const name = folder === root && place ? place.name : folder.n;
  renderLegend(`${name} · ${formatBytes(folder.s)}`, breakdown(folder));
}

function renderLegend(heading: string, b?: Breakdown, free?: number) {
  const title = Object.assign(document.createElement("strong"), { textContent: heading });
  if (!b) {
    const note = free !== undefined ? `${formatBytes(free)} free. Open it to see what's on it.` : "";
    legend.replaceChildren(title, Object.assign(document.createElement("div"), { textContent: note }));
    return;
  }
  const total = CATEGORIES.reduce((sum, c) => sum + b[c.id], 0);
  const bar = document.createElement("div");
  bar.className = "bar";
  const rows = document.createElement("div");
  rows.className = "rows";
  for (const c of CATEGORIES) {
    const bytes = b[c.id];
    if (total === 0 || bytes / total < 0.001) continue;
    const segment = document.createElement("span");
    segment.style.background = colorOf(c.id);
    segment.style.flexGrow = String(bytes);
    bar.append(segment);
    const row = document.createElement("div");
    const dot = document.createElement("i");
    dot.style.background = colorOf(c.id);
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
    const { from, to, start, duration, done } = glide;
    const t = Math.min(1, (now - start) / duration);
    moveCamera(unproject(towards(to, easings[tuning.easing](t)), from));
    if (t >= 1) {
      glide = undefined;
      done?.();
    }
  }
  if (fling) {
    moveCamera(unproject({ x: -fling.x * dt, y: -fling.y * dt }, cameraNow()));
    fling = { x: fling.x * tuning.friction ** (dt / 16.7), y: fling.y * tuning.friction ** (dt / 16.7) };
    if (Math.hypot(fling.x, fling.y) * 16.7 < 0.0003) fling = undefined;
  }
  let mapFade = scene === "map" ? 1 : 0;
  if (fade) {
    const t = Math.min(1, (now - fade.start) / FADE_MS);
    mapFade = fade.from + (fade.to - fade.from) * t;
    if (t >= 1) {
      const { done } = fade;
      fade = undefined;
      done();
    }
  }

  const start = performance.now();
  let cells = 0;
  if (scene === "picker") picker.draw(pickerCamera, places, drag?.moved || glide ? undefined : pickerHovered, now);
  if (mapFade > 0) {
    const busy = drag?.moved || glide || mapFade < 1;
    cells = map.draw(root, camera, current, busy ? undefined : hovered, mapFade);
  }
  frameTimes.push(performance.now() - start);
  if (frameTimes.length > 60) frameTimes.shift();
  const avg = frameTimes.reduce((a, b) => a + b, 0) / frameTimes.length;
  statsBar.textContent = `${cells} cells · ${avg.toFixed(1)} ms/frame`;
  if (glide || fling || fade) redraw();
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
  if (node.k === "d" && node.f !== undefined) lines.push(`${node.f.toLocaleString("en")} files`);
  if (node.s > 0 && node.k === "d") {
    const d = dominant(node);
    const label = CATEGORIES.find((c) => c.id === d.category)!.label.toLowerCase();
    lines.push(d.share > 0.95 ? `All ${label}` : `Mostly ${label} (${pct(d.share)})`);
  }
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
  if (e.button !== 0 || fade) return;
  canvas.setPointerCapture(e.pointerId);
  const z = map.toDisk(e.offsetX, e.offsetY);
  drag = { last: z, lastTime: e.timeStamp, startX: e.offsetX, startY: e.offsetY, moved: false, velocity: { x: 0, y: 0 } };
  glide = undefined;
  fling = undefined;
});

canvas.addEventListener("pointermove", (e) => {
  if (!root) return;
  if (!drag) {
    if (fade || glide) return;
    if (scene === "picker") {
      const hit = picker.hitTest(places, pickerCamera, e.offsetX, e.offsetY);
      if (hit !== pickerHovered) {
        pickerHovered = hit;
        updateLegend();
        redraw();
      }
      canvas.style.cursor = hit ? "pointer" : "default";
      return;
    }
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
    triedMoving("drag");
    canvas.style.cursor = "grabbing";
    hovered = undefined;
    pickerHovered = undefined;
    tip.hidden = true;
  }
  const z = map.toDisk(e.offsetX, e.offsetY);
  if (inside(drag.last) && inside(z)) {
    const c = cameraNow();
    moveCamera(follow(unproject(drag.last, c), drag.last, z, c));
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
    // A pause before letting go means "put it here", not "throw it". Touchpad
    // drags often stall briefly before the release, so the pause has to be
    // longer than that.
    const recent = e.timeStamp - ended.lastTime < 120;
    if (tuning.fling && recent && Math.hypot(ended.velocity.x, ended.velocity.y) * 16.7 > 0.003) {
      fling = ended.velocity;
      redraw();
    }
    return;
  }
  if (scene === "picker") {
    const hit = picker.hitTest(places, pickerCamera, e.offsetX, e.offsetY);
    if (hit) enterPlace(hit);
    return;
  }
  const hit = map.hitTest(root, camera, e.offsetX, e.offsetY);
  if (hit) {
    triedMoving("click");
    goTo(hit);
  }
});

// Two-finger scrolling on a touchpad arrives as wheel events: it pans the
// map the way the fingers move. A mouse wheel pans too (vertically, or
// sideways with Shift). Measured from the center, not the pointer, so the
// speed doesn't depend on where the pointer happens to be: near the rim a
// pixel is a long way in hyperbolic terms.
canvas.addEventListener(
  "wheel",
  (e) => {
    e.preventDefault();
    if (!root || fade) return;
    if (e.ctrlKey) {
      pinch(e);
      return;
    }
    const px = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? map.R : 1;
    let dx = e.deltaX * px;
    let dy = e.deltaY * px;
    if (e.shiftKey && dx === 0) [dx, dy] = [dy, 0];
    const to = { x: -dx / map.R, y: -dy / map.R };
    if (!inside(to)) return;
    glide = undefined;
    fling = undefined;
    hovered = undefined;
    pickerHovered = undefined;
    tip.hidden = true;
    triedMoving("scroll");
    const c = cameraNow();
    const center = { x: 0, y: 0 };
    moveCamera(follow(unproject(center, c), center, to, c));
  },
  { passive: false },
);

// Pinching (or Ctrl+wheel with a mouse) steps one level at a time: pinch
// out to go into what's under the fingers, pinch in to go up to the parent,
// and from the root out to the disk picker. A pinch sends a stream of small
// events, so they're added up, and a step only fires once enough has
// accumulated and the last step had a moment to start.
const PINCH_STEP = 40;
const PINCH_GAP_MS = 280;
let pinchSum = 0;
let pinchLast = 0;
let lastStep = 0;

function pinch(e: WheelEvent) {
  if (e.timeStamp - pinchLast > 300) pinchSum = 0;
  pinchLast = e.timeStamp;
  pinchSum += e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
  if (Math.abs(pinchSum) < PINCH_STEP || e.timeStamp - lastStep < PINCH_GAP_MS) return;
  const out = pinchSum > 0;
  pinchSum = 0;
  triedMoving("pinch");
  lastStep = e.timeStamp;
  if (out) stepOut();
  else stepIn(e.offsetX, e.offsetY);
}

function stepOut() {
  if (scene !== "map" || !current) return;
  if (current.parent) goTo(current.parent);
  else openPicker();
}

/** Into the cell under the pointer, or else the largest thing here. */
function stepIn(x: number, y: number) {
  if (scene === "picker") {
    const hit = picker.hitTest(places, pickerCamera, x, y);
    if (hit) enterPlace(hit);
    return;
  }
  if (!root || !current) return;
  const hit = map.hitTest(root, camera, x, y);
  const target = hit && hit !== current ? hit : kidsOf(current)[0];
  if (target) goTo(target);
}

canvas.addEventListener("pointerleave", () => {
  if (drag) return;
  hovered = undefined;
  pickerHovered = undefined;
  tip.hidden = true;
  redraw();
});

function back() {
  const previous = history.pop();
  if (previous) goTo(previous, false);
}

window.addEventListener("keydown", (e) => {
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
  if (e.key === "t") tuningPanel.hidden = !tuningPanel.hidden;
  if (e.key === "?") toggleHelp();
  if (e.key === "Escape" && !help.hidden) {
    help.hidden = true;
    return;
  }
  if (fade) return;
  if (scene === "picker") {
    if (e.key === "Escape" && place) enterPlace(place);
    if (e.key === "Home") glideTo(ORIGIN);
    if (e.key === "+" || e.key === "=") stepIn(map.cx, map.cy);
    return;
  }
  if (e.key === "Backspace" || e.key === "ArrowUp") {
    if (current?.parent) goTo(current.parent);
    else openPicker();
  }
  if (e.key === "ArrowLeft" && e.altKey) back();
  if (e.key === "Home" && root) goTo(root);
  if (e.key === "-") stepOut();
  if (e.key === "+" || e.key === "=") stepIn(map.cx, map.cy);
});
window.addEventListener("mouseup", (e) => {
  if (e.button === 3) back();
});

/** After layout values change, the map is rebuilt from scratch, viewed from the root. */
function relayout() {
  if (!root) return;
  const index = place ? places.indexOf(place) : -1;
  places = arrange(places);
  if (index >= 0) place = places[index];
  for (const p of places) {
    if (!p.tree) continue;
    clearLayout(p.tree);
    placeRoot(p.tree);
  }
  glide = undefined;
  fling = undefined;
  current = undefined;
  history.length = 0;
  if (scene === "map") setCamera(ORIGIN);
  else setPickerCamera(ORIGIN);
}

onThemeChange(() => {
  updateLegend();
  redraw();
});

const tuningPanel = createTuningPanel(document.getElementById("tuning")!, (key) => {
  const layoutKeys = ["rootRadius", "cellWidth", "minDepth", "maxDepth"];
  if (layoutKeys.includes(key)) relayout();
  else redraw();
});

function resize() {
  map.resize();
  picker.resize(map.cx, map.cy, map.R);
  if (waiting) map.drawMessage(waiting.title, waiting.detail);
  redraw();
}
window.addEventListener("resize", resize);
window.addEventListener("dragover", (e) => e.preventDefault());
window.addEventListener("drop", async (e) => {
  e.preventDefault();
  const file = e.dataTransfer?.files[0];
  if (file) load(JSON.parse(await file.text()));
});

// First-run hint: shown until the person has tried a few ways of moving
// around (or dismisses it), then never again. The full list is behind "?".
const hint = document.getElementById("hint")!;
const help = document.getElementById("help")!;
const tried = new Set<string>();
const HINT_KEY = "heft-hint-done";
if (!localStorage.getItem(HINT_KEY)) hint.hidden = false;
function triedMoving(how: string) {
  if (hint.hidden) return;
  tried.add(how);
  if (tried.size >= 2) dismissHint();
}
function dismissHint() {
  hint.hidden = true;
  localStorage.setItem(HINT_KEY, "1");
}
document.getElementById("hint-close")!.onclick = dismissHint;
function toggleHelp() {
  help.hidden = !help.hidden;
  // Someone who found the full list doesn't need the hint any more.
  if (!help.hidden) dismissHint();
}
document.getElementById("help-button")!.onclick = toggleHelp;

/** Until there's a map, the disc shows what's happening. */
let waiting: { title: string; detail: string } | undefined;
function showWaiting(title: string, detail: string) {
  waiting = { title, detail };
  map.drawMessage(title, detail);
}

resize();
const source = live ? "/api/scan?path=~" : `/${params.get("data") ?? "fixture.json"}`;
const started = performance.now();
let ticker: ReturnType<typeof setInterval> | undefined;
if (live) {
  // A home folder takes a few seconds; count them so it's clearly working.
  const tick = () => showWaiting("Home", `Scanning… ${Math.round((performance.now() - started) / 1000)} s`);
  tick();
  ticker = setInterval(tick, 500);
}
fetch(source)
  .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status}`))))
  .then((doc: ScanDocument) => {
    waiting = undefined;
    load(doc);
  })
  .catch(() => {
    if (live) showWaiting("Couldn't scan Home", "See the dev server's output");
    else showWaiting("No data", `Run npm run fixture, or drop a scan here`);
  })
  .finally(() => clearInterval(ticker));
