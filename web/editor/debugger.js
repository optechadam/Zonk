// The debugger, which opens on the right of the blocks. It pauses a running project, does one
// block at a time, and shows what the variables hold, what each stack is doing and which
// functions it is in. Breakpoints are set from a block's menu and kept in this browser, not in
// the project.

import { post, project } from "./api.js";
import { button, make } from "./page.js";

const OPEN = "zonk-debugger-open";
const BREAKPOINTS = "zonk-breakpoints:";
const SLOW_ON = "zonk-slow-on";
const SLOW_SECONDS = "zonk-slow-seconds";
/** The wait before each block in slow motion, in seconds: the least, the most, and to start. */
const SLOW_LEAST = 0.1;
const SLOW_MOST = 2;
const SLOW_START = 0.5;
const SIZE = "zonk-debugger-size";
const SMALL = "zonk-debugger-small";
/** Its width: the least, and to start. The most is part of the room beside the blocks. */
const NARROWEST = 260;
const STARTING = 340;
const WIDEST_SHARE = 0.7;
/** How much one press of an arrow key changes the width. */
const STEP = 40;
/** The sign on the button that minimizes it, and on the one that opens it out again. */
const TO_SMALL = "M9 5l7 7-7 7";
const TO_BIG = "M15 5l-7 7 7 7";
const TYPES = { number: "number", string: "string", boolean: "boolean" };
const DOING = {
  not_running: "Not running",
  running: "Running",
  paused: "Paused before",
  waiting: "Waiting",
  sound: "Playing",
  waiting_for_stacks: "Waiting for the stacks it sent a message to",
};

export class DebuggerPanel {
  #panel;
  #toggle;
  #blocks;
  #fail;
  #state;
  #pause;
  #step;
  #stepOver;
  #stepOut;
  #carryOn;
  #variables;
  /** Each variable's row as it is shown, by name, so a value that changes can pop. */
  #shown = new Map();
  /** The run whose variables are shown. */
  #shownRun = null;
  #stacks;
  #timer;
  #marks;
  #slowSwitch;
  #edge;
  #sizer;
  #speed;
  #speedWords;
  #project = null;
  #live = null;
  #wasPaused = false;

  /**
   * `toggle` opens and closes it. `blocks` is the block area. `fail(error)` shows what went
   * wrong, and `beforeStart()` saves the blocks before Step starts a project.
   */
  constructor(toggle, blocks, { fail, beforeStart }) {
    this.#toggle = toggle;
    this.#blocks = blocks;
    this.#fail = fail;
    const act = (action) => async () => {
      try {
        await action();
      } catch (error) {
        this.#fail(error);
      }
    };
    this.#state = make("p", { class: "debug-state", role: "status" });
    this.#pause = button("Pause", act(() => this.#ask("pause")));
    this.#step = button("Step", act(async () => {
      if (this.#isRunning()) {
        await this.#ask("step");
      } else {
        await beforeStart();
        await post(project(this.#project, "/run"), { step: true, breakpoints: this.#blocks.breakpoints, slow: this.slow });
      }
    }));
    this.#stepOver = button("Step over", act(() => this.#ask("step-over")));
    this.#stepOver.title = "Does the next block. A function it uses runs all at once.";
    this.#stepOut = button("Step out", act(() => this.#ask("step-out")));
    this.#stepOut.title = "Runs the rest of this function, and pauses after the block that used it.";
    this.#carryOn = button("Continue", act(() => this.#ask("keep-going")));
    this.#variables = make("dl", { class: "debug-variables" });
    this.#stacks = make("ol", { class: "debug-list debug-now" });
    this.#timer = make("p", { class: "debug-timer" });
    this.#marks = make("ul", { class: "debug-list debug-marks" });
    this.#slowSwitch = make("button", {
      type: "button", class: "switch", role: "switch", "aria-checked": String(localStorage.getItem(SLOW_ON) === "true"),
      onclick: act(() => {
        const on = this.#slowSwitch.getAttribute("aria-checked") !== "true";
        localStorage.setItem(SLOW_ON, String(on));
        this.#slowSwitch.setAttribute("aria-checked", String(on));
        return this.#tellSlow();
      }),
    }, checkBox(), "Slow motion");
    const kept = Number(localStorage.getItem(SLOW_SECONDS));
    const seconds = kept >= SLOW_LEAST && kept <= SLOW_MOST ? kept : SLOW_START;
    this.#speedWords = make("output", { for: "slow-speed" });
    this.#speed = make("input", {
      type: "range", id: "slow-speed", min: SLOW_LEAST, max: SLOW_MOST, step: 0.1, value: seconds,
      oninput: () => this.#sayHowSlow(),
      onchange: act(() => {
        localStorage.setItem(SLOW_SECONDS, this.#speed.value);
        return this.#tellSlow();
      }),
    });
    this.#sayHowSlow();
    this.#edge = make("div", {
      id: "debugger-edge",
      role: "separator",
      tabindex: "0",
      "aria-orientation": "vertical",
      "aria-label": "Debugger size",
      "aria-valuemin": String(NARROWEST),
      onkeydown: (event) => this.#key(event),
      onpointerdown: (event) => this.#grab(event),
    });
    this.#sizer = make("button", { type: "button", class: "z-btn z-plain z-icon", onclick: () => this.#minimize(!this.#isSmall()) },
      sign(TO_SMALL), make("span", { class: "z-unseen" }));
    // The strip lies under the title, as the console's does, so the whole title is easy to grab.
    this.#panel = make("section", { id: "debugger-panel", "aria-labelledby": "debugger-title", hidden: "" },
      make("div", { class: "debug-head" },
        this.#edge,
        make("h2", { id: "debugger-title" }, "Debugger"),
        this.#sizer),
      make("div", { class: "debug-body" },
        this.#state,
        make("div", { class: "row" }, this.#pause, this.#step, this.#stepOver, this.#stepOut, this.#carryOn),
        make("div", { class: "slow-motion" },
          this.#slowSwitch,
          make("label", { for: "slow-speed" }, "Wait before each block: ", this.#speedWords),
          this.#speed),
        make("h3", {}, "Variables"), this.#variables,
        make("h3", {}, "Blocks"), this.#stacks,
        make("h3", {}, "Timer"), this.#timer,
        make("h3", {}, "Breakpoints"), this.#marks));
    this.#minimize(localStorage.getItem(SMALL) === "true");
    addEventListener("resize", () => this.#resize(this.#size()));
    toggle.setAttribute("aria-expanded", "false");
    toggle.setAttribute("aria-controls", "debugger-panel");
    toggle.addEventListener("click", () => this.show(this.#panel.hidden));
    blocks.onBreakpoints((ids) => act(() => this.#keep(ids))());
    this.#draw();
  }

  get element() {
    return this.#panel;
  }

  /**
   * In slow motion, the seconds to wait before each block, or null. Slow motion is part of the
   * debugger: it is on only while the debugger is open and its switch is on.
   */
  get slow() {
    const on = !this.#panel.hidden && this.#slowSwitch.getAttribute("aria-checked") === "true";
    return on ? Number(this.#speed.value) : null;
  }

  #sayHowSlow() {
    const seconds = Number(this.#speed.value);
    this.#speedWords.textContent = `${seconds.toFixed(1)} ${seconds === 1 ? "second" : "seconds"}`;
  }

  /** Tells a running project how slowly to go, after a change here. */
  async #tellSlow() {
    if (this.#isRunning()) await post(`/api/runs/${this.#live.run}/slow`, { seconds: this.slow });
  }

  /** Starts again for another project, or for none. Its breakpoints come back. */
  watch(id) {
    this.#project = id;
    this.#live = null;
    this.#wasPaused = false;
    this.#blocks.showPaused(null);
    this.#blocks.showSlow(null);
    if (id) this.#blocks.setBreakpoints(saved(id));
    this.show(Boolean(id) && localStorage.getItem(OPEN) === "true");
  }

  /** Opens or closes it. The choice is kept in this browser. */
  show(open) {
    if (this.#project) localStorage.setItem(OPEN, String(open));
    const wasOpen = !this.#panel.hidden;
    this.#panel.hidden = !open;
    this.#toggle.setAttribute("aria-expanded", String(open));
    // Closing the debugger takes a running project out of slow motion, and opening it puts it back.
    if (wasOpen !== open) this.#tellSlow().catch((error) => this.#fail(error));
    if (open) this.#resize(this.#size());
    // Values that changed while it was closed don't pop when it opens.
    if (open && !wasOpen) this.#shown = new Map();
    this.#draw();
  }

  #isSmall() {
    return this.#panel.classList.contains("is-small");
  }

  /** Makes it a thin strip beside the blocks, or opens it out again. The choice is kept here. */
  #minimize(small) {
    localStorage.setItem(SMALL, String(small));
    this.#panel.classList.toggle("is-small", small);
    const words = small ? "Expand" : "Minimize";
    this.#sizer.title = words;
    this.#sizer.querySelector(".z-unseen").textContent = words;
    this.#sizer.querySelector("path").setAttribute("d", small ? TO_BIG : TO_SMALL);
    if (!small) this.#resize(this.#size());
  }

  /** The width it was given in this browser. */
  #size() {
    return Number(localStorage.getItem(SIZE)) || STARTING;
  }

  #widest() {
    const room = this.#panel.parentElement?.clientWidth || NARROWEST;
    return Math.max(NARROWEST, Math.round(room * WIDEST_SHARE));
  }

  #resize(wanted) {
    const widest = this.#widest();
    const size = Math.round(Math.min(Math.max(wanted, NARROWEST), widest));
    this.#panel.style.width = `${size}px`;
    this.#edge.setAttribute("aria-valuemax", String(widest));
    this.#edge.setAttribute("aria-valuenow", String(size));
    return size;
  }

  #keepWidth(wanted) {
    localStorage.setItem(SIZE, String(this.#resize(wanted)));
  }

  /** It is on the right, so the left arrow makes it wider. */
  #key(event) {
    const now = this.#panel.getBoundingClientRect().width;
    const sizes = {
      ArrowLeft: now + STEP,
      ArrowRight: now - STEP,
      Home: NARROWEST,
      End: this.#widest(),
    };
    if (!(event.key in sizes)) return;
    event.preventDefault();
    this.#keepWidth(sizes[event.key]);
  }

  #grab(event) {
    event.preventDefault();
    const edge = this.#edge;
    edge.setPointerCapture(event.pointerId);
    const { left, right } = this.#panel.getBoundingClientRect();
    // Keeps the spot that was grabbed under the pointer.
    const along = event.clientX - left;
    const move = (moved) => this.#keepWidth(right - (moved.clientX - along));
    const done = () => {
      edge.removeEventListener("pointermove", move);
      edge.removeEventListener("pointerup", done);
      edge.removeEventListener("pointercancel", done);
    };
    edge.addEventListener("pointermove", move);
    edge.addEventListener("pointerup", done);
    edge.addEventListener("pointercancel", done);
  }

  /** Called with each live update about the open project's run, or nothing. */
  heard(live) {
    this.#live = live ?? null;
    const paused = Boolean(live?.inside?.paused && live.inside.next_block);
    // Reaching a breakpoint opens the debugger, so the kid sees why everything stopped.
    if (paused && !this.#wasPaused && this.#panel.hidden) this.show(true);
    if (paused && !this.#wasPaused && this.#isSmall()) this.#minimize(false);
    this.#wasPaused = paused;
    this.#blocks.showPaused(paused ? live.inside.next_block : null);
    this.#blocks.showSlow(live?.inside?.slow ?? null);
    if (!this.#panel.hidden) this.#draw();
  }

  #isRunning() {
    return ["running", "keeping_on"].includes(this.#live?.phase) && Boolean(this.#live?.inside);
  }

  async #ask(what) {
    await post(`/api/runs/${this.#live.run}/${what}`);
  }

  /** Keeps the breakpoints in this browser, and tells a running project about them. */
  async #keep(ids) {
    if (!this.#project) return;
    localStorage.setItem(BREAKPOINTS + this.#project, JSON.stringify(ids));
    this.#draw();
    if (this.#isRunning()) await post(`/api/runs/${this.#live.run}/breakpoints`, { blocks: ids });
  }

  #draw() {
    if (this.#panel.hidden) return;
    const inside = this.#isRunning() ? this.#live.inside : null;
    const paused = Boolean(inside?.paused);
    const next = inside?.next_block ?? null;
    let state = "Not running. Press Step to start your project one block at a time.";
    if (paused && next) {
      const why = this.#blocks.breakpoints.includes(next) ? "Stopped at a breakpoint. " : "";
      state = `${why}Paused before: ${this.#words(next)}`;
    } else if (paused) {
      state = "Pausing. Each stack pauses when it finishes the block it's on.";
    } else if (inside) {
      state = "Running.";
    }
    this.#state.textContent = state;
    this.#pause.disabled = !inside || paused;
    this.#step.disabled = !this.#project || (inside !== null && !(paused && next));
    this.#stepOver.disabled = !(paused && next);
    this.#stepOut.disabled = !(paused && next && inside?.can_step_out);
    this.#carryOn.disabled = !paused;
    this.#drawVariables(inside);
    this.#drawStacks(inside);
    this.#timer.textContent = inside ? `${inside.timer.toFixed(2)} seconds` : "Not running.";
    this.#drawBreakpoints();
  }

  #drawVariables(inside) {
    const variables = inside?.variables ?? [];
    // A new run starts every variable again, so nothing has changed yet.
    const run = inside ? this.#live.run : null;
    if (run !== this.#shownRun) this.#shown = new Map();
    this.#shownRun = run;
    if (variables.length === 0) {
      this.#shown = new Map();
      this.#variables.replaceChildren(make("div", { class: "is-empty" },
        inside ? "This project has no variables." : "Variables show here while your project runs."));
      return;
    }
    const rows = variables.map(({ name, type, value }) => {
      const words = type === "string" ? `"${value}"` : String(value);
      const shown = this.#shown.get(name);
      if (shown?.type === type) {
        if (shown.words !== words) {
          shown.cell.textContent = words;
          shown.words = words;
          changed(shown.row);
        }
        return shown.row;
      }
      const cell = make("dd", {}, words);
      const row = make("div", {}, make("dt", {}, name, make("small", {}, ` ${TYPES[type] ?? type}`)), cell);
      this.#shown.set(name, { type, words, row, cell });
      return row;
    });
    const same = rows.length === this.#variables.children.length &&
      rows.every((row, at) => this.#variables.children[at] === row);
    if (!same) this.#variables.replaceChildren(...rows);
  }

  #drawStacks(inside) {
    const stacks = inside?.stacks ?? [];
    if (stacks.length === 0) {
      this.#stacks.replaceChildren(make("li", { class: "is-empty" }, "The block each stack is doing shows here while your project runs."));
      return;
    }
    this.#stacks.replaceChildren(...stacks.map(({ top, doing, seconds_left: left, block, calls = [] }) => {
      let words = DOING[doing] ?? doing;
      if (doing === "paused" && block) words = `${words}: ${this.#words(block)}`;
      else if ((doing === "waiting" || doing === "sound") && left !== null) words = `${words}, ${left.toFixed(1)} seconds left`;
      else if (doing === "running" && block) words = `${words}: ${this.#words(block)}`;
      return make("li", {},
        make("span", { class: "item" }, make("strong", {}, this.#words(top)), make("small", {}, words)),
        make("div", { class: "row" }, button("Show", () => this.#blocks.find(block ?? top))),
        calls.length > 0 ? this.#callStack(calls) : null);
    }));
  }

  /** The functions a stack is in, the innermost first: each one's inputs, and what used it. */
  #callStack(calls) {
    return make("div", { class: "debug-calls" },
      make("p", {}, "Call stack, innermost first"),
      make("ol", {}, ...calls.map(({ function: name, block, inputs }) => {
        const values = inputs.map(({ name: input, type, value }) =>
          `${input} = ${type === "string" ? `"${value}"` : String(value)}`);
        return make("li", {},
          make("span", { class: "item" },
            make("strong", {}, `In ${name}`),
            make("small", {}, values.length > 0 ? values.join(", ") : "No inputs"),
            make("small", {}, `Used by: ${this.#words(block)}`)),
          make("div", { class: "row" }, button("Show", () => this.#blocks.find(block))));
      })));
  }

  #drawBreakpoints() {
    const ids = this.#blocks.breakpoints;
    if (ids.length === 0) {
      this.#marks.replaceChildren(make("li", { class: "is-empty" },
        "None. Right-click a block and pick Add breakpoint, and your project pauses before it."));
      return;
    }
    this.#marks.replaceChildren(...ids.map((id) =>
      make("li", {},
        make("span", { class: "item" }, this.#words(id)),
        make("div", { class: "row" },
          button("Show", () => this.#blocks.find(id)),
          button("Remove", () => this.#blocks.toggleBreakpoint(id))))));
  }

  /** A block's words. One that was deleted since the project started has none. */
  #words(id) {
    return this.#blocks.describe(id) ?? "a block that isn't here any more";
  }
}

/**
 * Makes a variable's row pop because its value changed. A pop that is still going isn't started
 * again, so a value that changes all the time doesn't make the row flash.
 */
function changed(row) {
  // A hidden row never finishes a pop, so it would never pop again.
  if (row.classList.contains("is-changed") || !row.checkVisibility()) return;
  const done = (event) => {
    if (event.target !== row) return;
    row.classList.remove("is-changed");
    row.removeEventListener("animationend", done);
    row.removeEventListener("animationcancel", done);
  };
  row.addEventListener("animationend", done);
  row.addEventListener("animationcancel", done);
  row.classList.add("is-changed");
}

/** A drawn sign for a button, from one path. */
function sign(path) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const line = document.createElementNS("http://www.w3.org/2000/svg", "path");
  line.setAttribute("d", path);
  svg.append(line);
  return svg;
}

/** The box of a switch, with a tick in it when the switch is on. */
function checkBox() {
  const svg = (tag, settings) => {
    const element = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [name, value] of Object.entries(settings)) element.setAttribute(name, value);
    return element;
  };
  const box = svg("svg", { viewBox: "0 0 18 18", "aria-hidden": "true" });
  box.append(svg("rect", { x: 2, y: 2, width: 14, height: 14, rx: 3 }), svg("path", { d: "M5 9l3 3 5-6" }));
  return box;
}

/** The breakpoints kept for a project in this browser. */
function saved(id) {
  try {
    const ids = JSON.parse(localStorage.getItem(BREAKPOINTS + id));
    return Array.isArray(ids) ? ids.filter((found) => typeof found === "string") : [];
  } catch {
    return [];
  }
}
