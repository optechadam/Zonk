// Points at a part of the editor that a lesson names, with a ring around it. A lesson names a
// part in bold, with the words on the part itself, such as **ZONK!** or **Keep open**.

import { bringIntoSight } from "./page.js";

/** How far the ring stands off the part, in pixels: a gap, then the ring. */
const AWAY = 7;

const shown = (element) => {
  if (!element?.isConnected || !element.checkVisibility()) return null;
  const box = element.getBoundingClientRect();
  return box.width > 0 && box.height > 0 ? element : null;
};
const at = (selector) => () => document.querySelector(selector);
/** The first one of these with exactly these words. */
const withWords = (selector, words) => () =>
  [...document.querySelectorAll(selector)].find((part) => part.textContent.trim() === words && shown(part));
/** A drawer of blocks, by the ID the server gives it, so a changed title still finds it. */
const drawer = (id) => () => {
  const row = globalThis.Blockly?.getMainWorkspace()?.getToolbox()?.getToolboxItemById(`drawer-${id}`)?.getClickTarget?.();
  return row && shown(row) ? row : undefined;
};
/** A button at the top of the open drawer. */
const drawerButton = (words) => () =>
  [...document.querySelectorAll(".blocklyFlyoutButton")].find((button) => button.textContent.trim() === words);
/** A button in the debugger, or the button that opens it. */
const inDebugger = (words) => [withWords("#debugger-panel button, #debugger-panel label", words), at("#debugger")];

/**
 * The parts a lesson can point at, by the words on them. Each tries its places in turn: the part
 * itself, then where to go to find it.
 */
const PARTS = new Map([
  ["ZONK!", [at("#run")]],
  ["Stop", [at("#run")]],
  ...["Starting", "Running", "Paused", "Still on"].map((words) => [words, [at("#running")]]),
  ["Undo", [at("#undo")]],
  ["Redo", [at("#redo")]],
  ["Checkpoints", [at("#checkpoints")]],
  ["Log", [at("#log")]],
  ["My projects", [at("#projects")]],
  ["Pick a project", [withWords("#notices button", "Pick a project"), at("#projects")]],
  ["New project", [withWords("#notices button", "Pick a project"), at("#projects")]],
  ["Deleted projects", [at("#projects")]],
  ["Keep open", [at("#keep-open")]],
  ["Run when the Pi turns on", [at("#start-with-pi")]],
  ["Start order", [at("#starts")]],
  ["Debugger", [at("#debugger")]],
  ["Lessons", [at("#lessons")]],
  ["Console", [at(".console-toggle")]],
  ["Functions", [drawer("functions")]],
  ["Make a function", [drawerButton("Make a function"), drawer("functions")]],
  ["New variable", [drawerButton("New variable"), drawer("variables")]],
  ["+", [at(".blocklyZoomIn")]],
  ["−", [at(".blocklyZoomOut")]],
  ...["Step", "Step over", "Step out", "Pause", "Continue", "Slow motion"].map((words) => [words, inDebugger(words)]),
  ["Show the block", [withWords("#notices button", "Show the block")]],
]);

/** The words a part goes by, from a lesson's bold words: "Step:" is the Step button. */
const partName = (words) => words.trim().replace(/[:.]$/, "");

/** The words of every part a lesson can point at. */
export const PART_NAMES = [...PARTS.keys()];

/** Whether a lesson's bold words name a part that can be pointed at. */
export const namesPart = (words) => PARTS.has(partName(words));

/**
 * Where the part these words name can be seen now, or null: the part itself, or the place that
 * leads to it, with `itself` saying which.
 */
function place(words) {
  for (const [at, find] of (PARTS.get(partName(words)) ?? []).entries()) {
    const found = shown(find());
    if (found) return { element: found, itself: at === 0 };
  }
  return null;
}

/** The part these words name, or the place that leads to it, where it can be seen now, or null. */
export const findPart = (words) => place(words)?.element ?? null;

/** The name a lesson in another tab uses to send words to ring. */
export const LESSON_CHANNEL = "zonk-lessons";

/**
 * The ring. There is one, and it follows its part as the page moves. Pressing the part takes it
 * away, as it has done its job. Pressing the place that leads to the part doesn't: the ring moves
 * on to the part when it shows, such as a button in a drawer that opens.
 */
export class Pointer {
  #ring = null;
  #words = null;
  #frame = 0;
  #pressed = (event) => {
    const found = place(this.#words);
    if (found?.itself && found.element.contains(event.target)) this.hide();
  };

  /** Rings the part these words name. Says whether it could be seen. */
  show(words) {
    this.hide();
    const part = findPart(words);
    if (!part) return false;
    // A drawer low in a long list can be out of sight.
    bringIntoSight(part, { middle: true });
    this.#words = words;
    this.#ring = document.createElement("div");
    this.#ring.className = "pointer-ring";
    this.#ring.setAttribute("aria-hidden", "true");
    document.body.append(this.#ring);
    addEventListener("pointerdown", this.#pressed, { capture: true });
    this.#follow();
    return true;
  }

  hide() {
    cancelAnimationFrame(this.#frame);
    removeEventListener("pointerdown", this.#pressed, { capture: true });
    this.#ring?.remove();
    this.#ring = null;
    this.#words = null;
  }

  #follow() {
    const part = findPart(this.#words);
    // A part that goes away, such as a closed drawer's button, takes its ring with it.
    if (!part) {
      this.hide();
      return;
    }
    const box = part.getBoundingClientRect();
    // Round parts get a round ring, so it hugs them. The part can change, as a drawer opens.
    const round = parseFloat(getComputedStyle(part).borderTopLeftRadius) || 0;
    // A part at the edge of the window keeps its ring whole, inside the window.
    const left = Math.max(0, box.left - AWAY);
    const top = Math.max(0, box.top - AWAY);
    const right = Math.min(innerWidth, box.right + AWAY);
    const bottom = Math.min(innerHeight, box.bottom + AWAY);
    Object.assign(this.#ring.style, {
      borderRadius: round > 0 ? `${round + AWAY}px` : "",
      left: `${left}px`,
      top: `${top}px`,
      width: `${right - left}px`,
      height: `${bottom - top}px`,
    });
    this.#frame = requestAnimationFrame(() => this.#follow());
  }
}
