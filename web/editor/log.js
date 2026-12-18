// The log panel under the blocks. It stays open while you work, and shows new lines as they come.

import { get, project } from "./api.js";
import { button, make, when } from "./page.js";

const SIZE = "zonk-log-size";
const OPEN = "zonk-log-open";
const SMALLEST = 150;
const STARTING = 240;
/** How much one press of an arrow key changes the size. */
const STEP = 40;
/** A project that writes very fast can't make the page ask more often than this. */
const ASK_EVERY = 250;
/** Within this much of the end, the list counts as following the newest line. */
const NEAR_END = 8;

export class LogPanel {
  #panel;
  #edge;
  #list;
  #problem;
  #toggle;
  #find;
  #id = null;
  #heard = null;
  #asking = false;
  #again = false;

  /** `toggle` is the button that opens and closes it. `find` brings a block into view. */
  constructor(toggle, find) {
    this.#toggle = toggle;
    this.#find = find;
    this.#edge = make("div", {
      id: "log-edge",
      role: "separator",
      tabindex: "0",
      "aria-orientation": "horizontal",
      "aria-label": "Log size",
      "aria-valuemin": String(SMALLEST),
      onkeydown: (event) => this.#key(event),
      onpointerdown: (event) => this.#grab(event),
    });
    this.#problem = make("p", { class: "problem", role: "alert" });
    this.#list = make("ol", { class: "log", role: "log" });
    this.#panel = make("section", { id: "log-panel", "aria-labelledby": "log-title", hidden: "" },
      this.#edge,
      make("div", { class: "row log-head" },
        make("h2", { id: "log-title" }, "Log"),
        make("p", {}, "What your project did. Times count from when it started."),
        make("span", { class: "gap" }),
        make("a", { class: "z-btn z-plain", id: "log-copy", download: "zonk-log.txt" }, "Keep a copy"),
        button("Close", () => this.show(false))),
      this.#problem,
      this.#list);
    toggle.setAttribute("aria-expanded", "false");
    toggle.setAttribute("aria-controls", "log-panel");
    toggle.addEventListener("click", () => this.show(this.#panel.hidden));
    addEventListener("resize", () => this.#resize(this.#size()));
  }

  get element() {
    return this.#panel;
  }

  /** Shows the log of this project, or of none. */
  watch(id) {
    if (id === this.#id) return;
    this.#id = id;
    this.#heard = null;
    this.#list.replaceChildren();
    this.#panel.querySelector("#log-copy").href = id ? `${project(id, "/log")}?file=true` : "";
    if (id && localStorage.getItem(OPEN) === "true") this.show(true);
    else this.#close();
    if (this.#isOpen) this.#ask();
  }

  /** Opens or closes the panel. Whether it is open is kept in this browser. */
  show(open) {
    if (open && !this.#id) return;
    localStorage.setItem(OPEN, String(open));
    if (!open) {
      this.#close();
      return;
    }
    this.#panel.hidden = false;
    this.#toggle.setAttribute("aria-expanded", "true");
    this.#resize(this.#size());
    this.#ask();
  }

  /** Called with each live update: how many lines the open project's log has had. */
  heard(lines) {
    if (lines === this.#heard) return;
    this.#heard = lines;
    if (this.#isOpen) this.#ask();
  }

  get #isOpen() {
    return !this.#panel.hidden;
  }

  #close() {
    this.#panel.hidden = true;
    this.#toggle.setAttribute("aria-expanded", "false");
  }

  /** Asks the Pi for the log, at most a few times a second however often it changes. */
  async #ask() {
    if (this.#asking) {
      this.#again = true;
      return;
    }
    this.#asking = true;
    const id = this.#id;
    try {
      const lines = await get(project(id, "/log"));
      this.#problem.textContent = "";
      if (id === this.#id) this.#fill(lines);
    } catch (error) {
      this.#problem.textContent = error.message;
    }
    await new Promise((done) => setTimeout(done, ASK_EVERY));
    this.#asking = false;
    if (this.#again && this.#isOpen) {
      this.#again = false;
      this.#ask();
    }
  }

  #fill(lines) {
    const list = this.#list;
    const following = list.childElementCount === 0
      || list.scrollHeight - list.scrollTop - list.clientHeight < NEAR_END;
    list.replaceChildren(...lines.map(({ seconds, text, kind, block, when: at }) =>
      make("li", { class: `is-${kind}` },
        make("time", { title: when(at) }, `${seconds.toFixed(2)} s`),
        make("span", {}, text),
        block ? button("Show the block", () => this.#find(block)) : null)));
    if (lines.length === 0) list.append(make("li", {}, make("span", {}, "Nothing yet. Press ZONK! to run your project.")));
    // Someone reading older lines keeps their place.
    if (following) list.scrollTop = list.scrollHeight;
  }

  /** The size the panel was given in this browser. */
  #size() {
    // On a short screen it starts smaller, so the blocks keep most of the room.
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
