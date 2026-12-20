import { type Mobius, IDENTITY, compose, rotation } from "./geom";
import { type ScanDocument, type TreeNode, pathTo, placeRoot } from "./layout";
import { Renderer, formatBytes } from "./render";

const canvas = document.getElementById("disk") as HTMLCanvasElement;
const pathBar = document.getElementById("path")!;
const statsBar = document.getElementById("stats")!;
const renderer = new Renderer(canvas);

let focus: TreeNode | undefined;
let view: Mobius = IDENTITY;
let spinning = false;
let frameTimes: number[] = [];

function load(doc: ScanDocument) {
  placeRoot(doc.tree);
  setFocus(doc.tree);
}

function setFocus(node: TreeNode) {
  focus = node;
  view = IDENTITY;
  pathBar.replaceChildren();
  for (const n of pathTo(node)) {
    const button = document.createElement("button");
    button.textContent = n.n;
    button.onclick = () => setFocus(n);
    pathBar.append(button, " / ");
  }
  pathBar.append(formatBytes(node.s));
  redraw();
}

let pending = false;
function redraw() {
  if (pending) return;
  pending = true;
  requestAnimationFrame(frame);
}

function frame() {
  pending = false;
  if (!focus) return;
  if (spinning) view = compose(rotation(0.004), view);
  const stats = renderer.draw(focus, view);
  frameTimes.push(stats.ms);
  if (frameTimes.length > 60) frameTimes.shift();
  const avg = frameTimes.reduce((a, b) => a + b, 0) / frameTimes.length;
  statsBar.textContent = `${stats.nodes} nodes · ${avg.toFixed(1)} ms/frame`;
  if (spinning) redraw();
}

function resize() {
  renderer.resize();
  redraw();
}

canvas.addEventListener("click", (e) => {
  const node = renderer.hitTest(e.offsetX, e.offsetY);
  if (node) setFocus(node);
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Backspace" && focus?.parent) setFocus(focus.parent);
  if (e.key === "r") {
    spinning = !spinning;
    frameTimes = [];
    redraw();
  }
});

window.addEventListener("resize", resize);
window.addEventListener("dragover", (e) => e.preventDefault());
window.addEventListener("drop", async (e) => {
  e.preventDefault();
  const file = e.dataTransfer?.files[0];
  if (file) load(JSON.parse(await file.text()));
});

resize();
const data = new URLSearchParams(location.search).get("data") ?? "fixture.json";
fetch(`/${data}`)
  .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status}`))))
  .then(load)
  .catch(() => {
    statsBar.textContent = `No ${data}; run \`npm run fixture\` or drop a scan.`;
  });
