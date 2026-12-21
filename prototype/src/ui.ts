// Small pieces of interface around the disk: a toast for results (with an
// undo), a confirmation dialog, and the right-click menu.

import type { Action } from "./info";

const toast = document.getElementById("toast")!;
let toastTimer: ReturnType<typeof setTimeout> | undefined;

/** A short message at the bottom, optionally with one button (Undo). */
export function showToast(text: string, button?: { label: string; run: () => void }, ms = 7000): void {
  const message = Object.assign(document.createElement("span"), { textContent: text });
  const parts: HTMLElement[] = [message];
  if (button) {
    const b = Object.assign(document.createElement("button"), { textContent: button.label });
    b.onclick = () => {
      toast.hidden = true;
      button.run();
    };
    parts.push(b);
  }
  toast.replaceChildren(...parts);
  toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (toast.hidden = true), ms);
}

/**
 * Asks before something consequential. Cancel has the focus, so Enter on
 * reflex doesn't confirm.
 */
export function confirmAction(title: string, body: string, confirmLabel: string): Promise<boolean> {
  const dialog = document.getElementById("confirm") as HTMLDialogElement;
  const heading = Object.assign(document.createElement("strong"), { textContent: title });
  const text = Object.assign(document.createElement("p"), { textContent: body });
  const cancel = Object.assign(document.createElement("button"), { textContent: "Cancel" });
  const ok = Object.assign(document.createElement("button"), { textContent: confirmLabel, className: "danger" });
  const buttons = document.createElement("div");
  buttons.className = "buttons";
  buttons.append(cancel, ok);
  dialog.replaceChildren(heading, text, buttons);
  return new Promise((answer) => {
    cancel.onclick = () => dialog.close("cancel");
    ok.onclick = () => dialog.close("ok");
    dialog.onclose = () => answer(dialog.returnValue === "ok");
    dialog.returnValue = "";
    dialog.showModal();
    cancel.focus();
  });
}

const menu = document.getElementById("menu")!;

/** The right-click menu at a screen point. */
export function showMenu(x: number, y: number, title: string, actions: Action[]): void {
  const heading = Object.assign(document.createElement("div"), { textContent: title, className: "heading" });
  const items = actions.map((a) => {
    const item = Object.assign(document.createElement("button"), { textContent: a.label });
    if (a.danger) item.className = "danger";
    if (a.unavailable) {
      item.disabled = true;
      item.title = a.unavailable;
    } else {
      item.onclick = () => {
        hideMenu();
        a.run();
      };
    }
    return item;
  });
  menu.replaceChildren(heading, ...items);
  menu.hidden = false;
  // Keep it on screen.
  const { width, height } = menu.getBoundingClientRect();
  menu.style.left = `${Math.min(x, window.innerWidth - width - 8)}px`;
  menu.style.top = `${Math.min(y, window.innerHeight - height - 8)}px`;
}

export function hideMenu(): void {
  menu.hidden = true;
}

export const menuOpen = () => !menu.hidden;

window.addEventListener("pointerdown", (e) => {
  if (!menu.hidden && !menu.contains(e.target as Node)) hideMenu();
});
