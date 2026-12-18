// The run console, pinned under the blocks. It shows what the project prints while it runs, and
// stays open while you work. Nothing in it is saved: that is what the log is for.

import { make } from "./page.js";

const SIZE = "zonk-console-size";
const OPEN = "zonk-console-open";
const SMALLEST = 150;
const STARTING = 240;
/** How much one press of an arrow key changes the size. */
const STEP = 40;
/** The page keeps this many lines. Older ones go, so a chatty project can't slow it down. */
const MOST_LINES = 1000;
/** Within this much of the end, the list counts as following the newest line. */
const NEAR_END = 8;
const EMPTY = "Nothing printed yet. Use a print block, then press ZONK!";

export class ConsolePanel {
  #panel;
  #edge;
  #list;
  #toggle;
  #run = null;
  #printed = 0;

  /** `toggle` is the button that opens and closes it. It is the only one, so the console keeps its room for lines. */
  constructor(toggle) {
    this.#toggle = toggle;
    this.#edge = make("div", {
      id: "console-edge",
      role: "separator",
      tabindex: "0",
      "aria-orientation": "horizontal",
      "aria-label": "Console size",
      "aria-valuemin": String(SMALLEST),
      onkeydown: (event) => this.#key(event),
      onpointerdown: (event) => this.#grab(event),
    });
    this.#list = make("ol", { class: "console", role: "log" });
    this.#panel = make("section", { id: "console-panel", "aria-labelledby": "console-title", hidden: "" },
      // The strip lies under the title, so the title takes no room of its own and grabbing it works too.
      make("div", { class: "row console-head" },
        this.#edge,
        make("h2", { id: "console-title" }, "Console"),
        make("p", {}, "What your project prints while it runs. It isn't saved.")),
      this.#list);
    toggle.setAttribute("aria-expanded", "false");
    toggle.setAttribute("aria-controls", "console-panel");
    toggle.addEventListener("click", () => this.show(this.#panel.hidden));
    addEventListener("resize", () => this.#resize(this.#size()));
    this.#clear();
  }

  get element() {
    return this.#panel;
  }

  /** Starts again for another project, or for none. */
  watch(id) {
    this.#run = null;
    this.#printed = 0;
    this.#clear();
    if (id && localStorage.getItem(OPEN) === "true") this.show(true);
    else this.#close();
  }

  /**
   * Opens or closes it. The choice is kept in this browser. Until someone chooses, the console
   * opens by itself the first time a project prints.
   */
  show(open) {
    localStorage.setItem(OPEN, String(open));
    if (open) this.#open();
    else this.#close();
  }

  /** Called with each live update about the open project's run, or nothing. */
  heard(live) {
    if (!live) return;
    if (live.run !== this.#run) {
      // Every run starts with an empty console.
      this.#run = live.run;
      this.#printed = 0;
      this.#clear();
    }
    const fresh = Math.min(live.printed - this.#printed, live.console.length);
    this.#printed = live.printed;
    if (fresh <= 0) return;
    if (this.#panel.hidden && localStorage.getItem(OPEN) === null) this.#open();
    const list = this.#list;
    const following = list.scrollHeight - list.scrollTop - list.clientHeight < NEAR_END;
    if (list.querySelector(".is-empty")) list.replaceChildren();
    list.append(...live.console.slice(-fresh).map((line) => make("li", {}, line)));
    while (list.childElementCount > MOST_LINES) list.firstElementChild.remove();
    // Someone reading older lines keeps their place.
    if (following) list.scrollTop = list.scrollHeight;
  }

  #clear() {
    this.#list.replaceChildren(make("li", { class: "is-empty" }, EMPTY));
  }

  #open() {
    this.#panel.hidden = false;
    this.#toggle.setAttribute("aria-expanded", "true");
    this.#resize(this.#size());
    this.#list.scrollTop = this.#list.scrollHeight;
  }

  #close() {
    this.#panel.hidden = true;
    this.#toggle.setAttribute("aria-expanded", "false");
  }

  /** The size it was given in this browser. On a short screen it starts smaller. */
  #size() {
    return Number(localStorage.getItem(SIZE)) || Math.min(STARTING, this.#tallest() * 0.4);
  }

  #tallest() {
    return this.#panel.parentElement?.clientHeight || SMALLEST;
  }

  #resize(wanted) {
    const tallest = Math.max(SMALLEST, this.#tallest());
    const size = Math.round(Math.min(Math.max(wanted, SMALLEST), tallest));
    this.#panel.style.height = `${size}px`;
    this.#edge.setAttribute("aria-valuemax", String(tallest));
    this.#edge.setAttribute("aria-valuenow", String(size));
    return size;
  }

  #keep(wanted) {
    localStorage.setItem(SIZE, String(this.#resize(wanted)));
  }

  #key(event) {
    const now = this.#panel.getBoundingClientRect().height;
    const sizes = {
      ArrowUp: now + STEP,
      ArrowDown: now - STEP,
      Home: SMALLEST,
      End: this.#tallest(),
    };
    if (!(event.key in sizes)) return;
    event.preventDefault();
    this.#keep(sizes[event.key]);
  }

  #grab(event) {
    event.preventDefault();
    const edge = this.#edge;
    edge.setPointerCapture(event.pointerId);
    const { top, bottom } = this.#panel.getBoundingClientRect();
    // Keeps the spot that was grabbed under the pointer.
    const below = event.clientY - top;
    const move = (moved) => this.#keep(bottom - (moved.clientY - below));
    const done = () => {
      edge.removeEventListener("pointermove", move);
      edge.removeEventListener("pointerup", done);
      edge.removeEventListener("pointercancel", done);
    };
    edge.addEventListener("pointermove", move);
    edge.addEventListener("pointerup", done);
    edge.addEventListener("pointercancel", done);
  }
}
