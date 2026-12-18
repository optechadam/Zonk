// The debugger, which opens on the right of the blocks. It pauses a running project, does one
// block at a time, and shows what the variables hold and what each stack is doing. Breakpoints
// are set from a block's menu and kept in this browser, not in the project.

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
  #carryOn;
  #variables;
  #stacks;
  #timer;
  #marks;
  #slowSwitch;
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
    this.#carryOn = button("Continue", act(() => this.#ask("keep-going")));
    this.#variables = make("dl", { class: "debug-variables" });
    this.#stacks = make("ol", { class: "debug-list" });
    this.#timer = make("p", { class: "debug-timer" });
    this.#marks = make("ul", { class: "debug-list" });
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
    this.#panel = make("section", { id: "debugger-panel", "aria-labelledby": "debugger-title", hidden: "" },
      make("h2", { id: "debugger-title" }, "Debugger"),
      this.#state,
      make("div", { class: "row" }, this.#pause, this.#step, this.#carryOn),
      make("div", { class: "slow-motion" },
        this.#slowSwitch,
        make("label", { for: "slow-speed" }, "Wait before each block: ", this.#speedWords),
        this.#speed),
      make("h3", {}, "Variables"), this.#variables,
      make("h3", {}, "Stacks"), this.#stacks,
      make("h3", {}, "Timer"), this.#timer,
      make("h3", {}, "Breakpoints"), this.#marks);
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
    this.#draw();
  }

  /** Called with each live update about the open project's run, or nothing. */
  heard(live) {
    this.#live = live ?? null;
    const paused = Boolean(live?.inside?.paused && live.inside.next_block);
    // Reaching a breakpoint opens the debugger, so the kid sees why everything stopped.
    if (paused && !this.#wasPaused && this.#panel.hidden) this.show(true);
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
    this.#carryOn.disabled = !paused;
    this.#drawVariables(inside);
    this.#drawStacks(inside);
    this.#timer.textContent = inside ? `${inside.timer.toFixed(2)} seconds` : "Not running.";
    this.#drawBreakpoints();
  }

  #drawVariables(inside) {
    const variables = inside?.variables ?? [];
    if (variables.length === 0) {
      this.#variables.replaceChildren(make("div", { class: "is-empty" },
        inside ? "This project has no variables." : "Variables show here while your project runs."));
      return;
    }
    this.#variables.replaceChildren(...variables.map(({ name, type, value }) =>
      make("div", {},
        make("dt", {}, name, make("small", {}, ` ${TYPES[type] ?? type}`)),
        make("dd", {}, type === "string" ? `"${value}"` : String(value)))));
  }

  #drawStacks(inside) {
    const stacks = inside?.stacks ?? [];
    if (stacks.length === 0) {
      this.#stacks.replaceChildren(make("li", { class: "is-empty" }, "Stacks show here while your project runs."));
      return;
    }
    this.#stacks.replaceChildren(...stacks.map(({ top, doing, seconds_left: left, block }) => {
      let words = DOING[doing] ?? doing;
      if (doing === "paused" && block) words = `${words}: ${this.#words(block)}`;
      else if ((doing === "waiting" || doing === "sound") && left !== null) words = `${words}, ${left.toFixed(1)} seconds left`;
      else if (doing === "running" && block) words = `${words}: ${this.#words(block)}`;
      return make("li", {},
        make("span", { class: "item" }, make("strong", {}, this.#words(top)), make("small", {}, words)),
        button("Show", () => this.#blocks.find(block ?? top)));
    }));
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
        button("Show", () => this.#blocks.find(id)),
        button("Remove", () => this.#blocks.toggleBreakpoint(id)))));
  }

  /** A block's words. One that was deleted since the project started has none. */
  #words(id) {
    return this.#blocks.describe(id) ?? "a block that isn't here any more";
  }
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
