// The debugger, which opens on the right of the blocks. It pauses a running project, does one
// block at a time, and shows what the variables hold and what each stack is doing. Breakpoints
// are set from a block's menu and kept in this browser, not in the project.

import { post, project } from "./api.js";
import { button, make } from "./page.js";

const OPEN = "zonk-debugger-open";
const BREAKPOINTS = "zonk-breakpoints:";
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
        await post(project(this.#project, "/run"), { step: true, breakpoints: this.#blocks.breakpoints });
      }
    }));
    this.#carryOn = button("Continue", act(() => this.#ask("keep-going")));
    this.#variables = make("dl", { class: "debug-variables" });
    this.#stacks = make("ol", { class: "debug-list" });
    this.#timer = make("p", { class: "debug-timer" });
    this.#marks = make("ul", { class: "debug-list" });
    this.#panel = make("section", { id: "debugger-panel", "aria-labelledby": "debugger-title", hidden: "" },
      make("h2", { id: "debugger-title" }, "Debugger"),
      this.#state,
      make("div", { class: "row" }, this.#pause, this.#step, this.#carryOn),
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

  /** Starts again for another project, or for none. Its breakpoints come back. */
  watch(id) {
    this.#project = id;
    this.#live = null;
    this.#wasPaused = false;
    this.#blocks.showPaused(null);
    if (id) this.#blocks.setBreakpoints(saved(id));
    this.show(Boolean(id) && localStorage.getItem(OPEN) === "true");
  }

  /** Opens or closes it. The choice is kept in this browser. */
  show(open) {
    if (this.#project) localStorage.setItem(OPEN, String(open));
    this.#panel.hidden = !open;
    this.#toggle.setAttribute("aria-expanded", String(open));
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

/** The breakpoints kept for a project in this browser. */
function saved(id) {
  try {
    const ids = JSON.parse(localStorage.getItem(BREAKPOINTS + id));
    return Array.isArray(ids) ? ids.filter((found) => typeof found === "string") : [];
  } catch {
    return [];
  }
}
