// The tuning panel (T): sliders for the values in tuning.ts. A development
// aid for finding the right feel, not part of the eventual app.

import { type Easing, type Tuning, defaults, easings, reset, save, tuning } from "./tuning";

type NumberKey = { [K in keyof Tuning]: Tuning[K] extends number ? K : never }[keyof Tuning];

const sliders: { key: NumberKey; label: string; min: number; max: number; step: number }[] = [
  { key: "rootRadius", label: "Root size", min: 0.3, max: 1.8, step: 0.05 },
  { key: "cellWidth", label: "Cell width", min: 0.6, max: 3, step: 0.1 },
  { key: "minDepth", label: "Min cell depth", min: 0.3, max: 2, step: 0.05 },
  { key: "maxDepth", label: "Max cell depth", min: 2, max: 12, step: 0.5 },
  { key: "minShare", label: "Group below", min: 0.002, max: 0.05, step: 0.001 },
  { key: "glideBase", label: "Glide base (ms)", min: 100, max: 800, step: 10 },
  { key: "glidePerUnit", label: "Glide per unit (ms)", min: 0, max: 300, step: 10 },
  { key: "glideMax", label: "Glide max (ms)", min: 200, max: 1500, step: 50 },
  { key: "friction", label: "Fling friction", min: 0.8, max: 0.98, step: 0.005 },
];

export function createTuningPanel(root: HTMLElement, onChange: (key: keyof Tuning) => void): HTMLElement {
  const changed = (key: keyof Tuning) => {
    save();
    onChange(key);
  };

  const build = () => {
    const rows: HTMLElement[] = [];
    for (const s of sliders) {
      const value = document.createElement("output");
      value.textContent = format(tuning[s.key]);
      const input = Object.assign(document.createElement("input"), {
        type: "range",
        min: String(s.min),
        max: String(s.max),
        step: String(s.step),
        value: String(tuning[s.key]),
      });
      const label = row(s.label, tuning[s.key] === defaults[s.key]);
      input.oninput = () => {
        tuning[s.key] = Number(input.value);
        value.textContent = format(tuning[s.key]);
        label.firstElementChild!.className = tuning[s.key] === defaults[s.key] ? "" : "changed";
        changed(s.key);
      };
      label.append(input, value);
      rows.push(label);
    }

    const easing = document.createElement("select");
    for (const name of Object.keys(easings)) easing.append(new Option(name, name, false, name === tuning.easing));
    easing.onchange = () => {
      tuning.easing = easing.value as Easing;
      changed("easing");
    };
    const easingRow = row("Easing", tuning.easing === defaults.easing);
    easingRow.append(easing);
    rows.push(easingRow);

    const fling = Object.assign(document.createElement("input"), { type: "checkbox", checked: tuning.fling });
    fling.onchange = () => {
      tuning.fling = fling.checked;
      changed("fling");
    };
    const flingRow = row("Fling", tuning.fling === defaults.fling);
    flingRow.append(fling);
    rows.push(flingRow);

    const resetButton = Object.assign(document.createElement("button"), { textContent: "Reset" });
    resetButton.onclick = () => {
      reset();
      build();
      onChange("rootRadius");
    };
    const copyButton = Object.assign(document.createElement("button"), { textContent: "Copy values" });
    copyButton.onclick = async () => {
      await navigator.clipboard.writeText(JSON.stringify(tuning, null, 2));
      copyButton.textContent = "Copied";
      setTimeout(() => (copyButton.textContent = "Copy values"), 1200);
    };
    const buttons = document.createElement("div");
    buttons.className = "buttons";
    buttons.append(resetButton, copyButton);

    const title = Object.assign(document.createElement("strong"), { textContent: "Tuning (T to hide)" });
    root.replaceChildren(title, ...rows, buttons);
  };

  build();
  return root;
}

function row(text: string, isDefault: boolean): HTMLLabelElement {
  const label = document.createElement("label");
  const name = Object.assign(document.createElement("span"), { textContent: text });
  if (!isDefault) name.className = "changed";
  label.append(name);
  return label;
}

const format = (n: number) => (Number.isInteger(n) ? String(n) : n.toFixed(3).replace(/0+$/, ""));
