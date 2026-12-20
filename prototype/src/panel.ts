// A plain sorted list beside the disk, for the small items a group stands
// for. Folders in the list can be opened in place, so everything is still
// reachable, just not as nodes in the disk.

import type { TreeNode } from "./layout";
import { formatBytes } from "./render";

/** Rows beyond this are summarized, so a group of 50,000 files stays quick. */
const MAX_ROWS = 400;

interface Level {
  title: string;
  items: TreeNode[];
}

export class ListPanel {
  private levels: Level[] = [];
  /** The group the panel was opened for. */
  group: TreeNode | undefined;
  onClose: () => void = () => {};

  constructor(private root: HTMLElement) {}

  open(group: TreeNode): void {
    this.group = group;
    const where = group.parent ? `in ${group.parent.n}` : "";
    this.levels = [{ title: `${group.n} ${where}`.trim(), items: group.members ?? [] }];
    this.render();
  }

  close(): void {
    this.group = undefined;
    this.root.hidden = true;
    this.onClose();
  }

  private openFolder(folder: TreeNode): void {
    this.levels.push({ title: folder.n, items: folder.c ?? [] });
    this.render();
  }

  private render(): void {
    const level = this.levels[this.levels.length - 1]!;
    this.root.hidden = false;

    const header = el("header");
    const crumbs = el("nav");
    this.levels.forEach((l, i) => {
      if (i > 0) crumbs.append(" / ");
      if (i === this.levels.length - 1) {
        crumbs.append(el("span", l.title));
      } else {
        const b = el("button", l.title);
        b.onclick = () => {
          this.levels.length = i + 1;
          this.render();
        };
        crumbs.append(b);
      }
    });
    const close = el("button", "×");
    close.className = "close";
    close.title = "Close";
    close.onclick = () => this.close();
    header.append(crumbs, close);

    const total = level.items.reduce((sum, n) => sum + n.s, 0);
    const summary = el("p", `${level.items.length.toLocaleString("en")} items · ${formatBytes(total)}`);
    summary.className = "summary";

    const list = el("ul");
    const largest = level.items[0]?.s ?? 0;
    for (const item of level.items.slice(0, MAX_ROWS)) {
      const row = el("li");
      const dot = el("span");
      dot.className = `dot ${item.k}`;
      const name = el("span", item.n);
      name.className = "name";
      name.title = item.n;
      const size = el("span", formatBytes(item.s));
      size.className = "size";
      const bar = el("span");
      bar.className = "bar";
      bar.style.width = `${largest > 0 ? (100 * item.s) / largest : 0}%`;
      row.append(dot, name, size, bar);
      if (item.k === "d" && item.c?.length) {
        row.classList.add("folder");
        row.onclick = () => this.openFolder(item);
      }
      list.append(row);
    }
    if (level.items.length > MAX_ROWS) {
      const rest = level.items.slice(MAX_ROWS);
      const restSize = rest.reduce((sum, n) => sum + n.s, 0);
      const more = el("li", `and ${rest.length.toLocaleString("en")} more · ${formatBytes(restSize)}`);
      more.className = "more";
      list.append(more);
    }

    this.root.replaceChildren(header, summary, list);
  }
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (text !== undefined) e.textContent = text;
  return e;
}
