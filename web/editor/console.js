// The run console, pinned under the blocks. It shows what the project prints while it runs, and
// stays open while you work. Closed, it is a bar with its title, which opens it again. Nothing in
// it is saved: that is what the log is for. When an "ask" block waits for an answer, a line to
// type it in shows under the printed lines.

import { post } from "./api.js";
import { make } from "./page.js";
import { sign } from "./side.js";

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
/** The sign on its title: it points the way the console goes. */
const TO_OPEN = "M5 15l7-7 7 7";
const TO_CLOSE = "M5 9l7 7 7-7";

export class ConsolePanel {
  #panel;
  #edge;
  #list;
  #toggle;
  #run = null;
  #printed = 0;
  #answer;
  #typed;
  #canAnswer = false;
  /** What the answer line is for now: the run, the question, and how many lines were printed. */
  #asked = null;
  #fail;

  /**
   * It is shown only while a project is open, and starts closed. `fail(error)` shows an answer
   * that couldn't be sent.
   */
  constructor({ fail = () => {} } = {}) {
    this.#fail = fail;
    this.#toggle = make("button", {
      type: "button",
      id: "console",
      class: "console-toggle",
      "aria-expanded": "false",
      "aria-controls": "console-lines",
      onclick: () => this.show(!this.isOpen),
    }, sign(TO_OPEN), "Console");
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
    this.#list = make("ol", { id: "console-lines", class: "console", role: "log" });
    this.#typed = make("input", {
      id: "console-answer-text", autocomplete: "off", spellcheck: "false", maxlength: 200,
    });
    this.#answer = make("form", {
      id: "console-answer", class: "console-answer", hidden: "",
      onsubmit: (event) => {
        event.preventDefault();
        this.#send();
      },
    },
    // The prompt mark, as in a terminal. The question is the line's name for a screen reader.
    make("label", { for: "console-answer-text", class: "prompt" }, make("span", { "aria-hidden": "true" }, ">")),
    this.#typed,
    make("button", { class: "z-btn z-plain" }, "Answer"));
    this.#panel = make("section", { id: "console-panel", class: "is-closed", "aria-labelledby": "console-title", hidden: "" },
      // The strip lies under the title, so the title row takes no room of its own, and grabbing
      // the row beside the title works too.
      make("div", { class: "row console-head" },
        this.#edge,
        make("h2", { id: "console-title" }, this.#toggle),
        make("p", {}, "What your project prints while it runs. It isn't saved.")),
      this.#list,
      this.#answer);
    addEventListener("resize", () => {
      if (this.isOpen) this.#resize(this.#size());
    });
    this.#clear();
  }

  get element() {
    return this.#panel;
  }

  get isOpen() {
    return !this.#panel.classList.contains("is-closed");
  }

  /**
   * Starts again for another project, or for none. It is there only with a project. A page that
   * is only looking can't answer.
   */
  watch(id, { canAnswer = true } = {}) {
    this.#run = null;
    this.#printed = 0;
    this.#canAnswer = canAnswer;
    this.#clear();
    this.#ask(null);
    this.#panel.hidden = !id;
    if (id && localStorage.getItem(OPEN) === "true") this.#open();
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
    this.#ask(live?.inside?.asking && this.#canAnswer ? live : null);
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
    if (!this.isOpen && localStorage.getItem(OPEN) === null) this.#open();
    const list = this.#list;
    const following = list.scrollHeight - list.scrollTop - list.clientHeight < NEAR_END;
    if (list.querySelector(".is-empty")) list.replaceChildren();
    list.append(...live.console.slice(-fresh).map((line) => make("li", {}, line)));
    while (list.childElementCount > MOST_LINES) list.firstElementChild.remove();
    // Someone reading older lines keeps their place.
    if (following) list.scrollTop = list.scrollHeight;
  }

  /**
   * Shows the line to type an answer in while the run asks, or hides it. A new question, or the
   * same one asked again, opens the console and makes the line pop, so it is seen.
   */
  #ask(live) {
    const asking = live?.inside?.asking;
    const asked = asking ? `${live.run} ${live.printed} ${asking.text}` : null;
    if (asked === this.#asked) return;
    this.#asked = asked;
    this.#answer.hidden = !asking;
    if (!asking) return;
    this.#typed.setAttribute("aria-label", asking.text);
    this.#typed.inputMode = asking.number ? "decimal" : "text";
    if (!this.isOpen) this.#open();
    this.#answer.classList.remove("is-new");
    // Starts the pop again, even if it is still going.
    void this.#answer.offsetWidth;
    this.#answer.classList.add("is-new");
    // Someone who just pressed ZONK! can type at once. Keys meant for the blocks stay there.
    const focus = document.activeElement;
    if (!focus || focus === document.body || focus.id === "run") this.#typed.focus();
    this.#list.scrollTop = this.#list.scrollHeight;
  }

  async #send() {
    const run = this.#run;
    if (!run || this.#answer.hidden) return;
    const text = this.#typed.value;
    this.#typed.value = "";
    try {
      await post(`/api/runs/${run}/answer`, { text });
    } catch (error) {
      this.#typed.value = text;
      this.#fail(error);
    }
  }

  #clear() {
    this.#list.replaceChildren(make("li", { class: "is-empty" }, EMPTY));
  }

  #open() {
    this.#panel.classList.remove("is-closed");
    this.#toggle.setAttribute("aria-expanded", "true");
    this.#toggle.querySelector("path").setAttribute("d", TO_CLOSE);
    this.#resize(this.#size());
    this.#list.scrollTop = this.#list.scrollHeight;
  }

  /** Closed, only its title row is left, as a bar under the blocks. */
  #close() {
    this.#panel.classList.add("is-closed");
    this.#panel.style.height = "";
    this.#toggle.setAttribute("aria-expanded", "false");
    this.#toggle.querySelector("path").setAttribute("d", TO_OPEN);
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
