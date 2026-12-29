// The debugger, which opens on the right of the blocks. It pauses a running project, does one
// block at a time, and shows what the variables hold, what each stack is doing and which
// functions it is in. Breakpoints are set from a block's menu and kept in this browser, not in
// the project.

import { post, project } from "./api.js";
import { kept } from "./kept.js";
import { button, make } from "./page.js";
import { SidePanel } from "./side.js";

const BREAKPOINTS = "breakpoints:";
const SLOW_ON = "slow-on";
const SLOW_SECONDS = "slow-seconds";
/** The wait before each block in slow motion, in seconds: the least, the most, and to start. */
const SLOW_LEAST = 0.1;
const SLOW_MOST = 2;
const SLOW_START = 0.5;
const TYPES = {
  number: "number", string: "string", boolean: "boolean",
  list_of_numbers: "list of numbers", list_of_strings: "list of strings", list_of_booleans: "list of booleans",
};
/** The type of a list's items, by the list's type. */
const ITEMS = { list_of_numbers: "number", list_of_strings: "string", list_of_booleans: "boolean" };
/** A list shows this many items. The rest fold into a line that opens them. */
const ITEMS_SHOWN = 20;

/** A value as the panel writes it: a string in quotes, so its spaces can be seen. */
const written = (type, value) => (type === "string" ? `"${value}"` : String(value));

/**
 * A list's items, each with its position, counting from 0. The item the last block read or
 * changed is marked, with words too. After the first few, the rest fold into a line that opens
 * them: `open` says whether it starts open.
 */
function listView(type, items, touched, open) {
  if (items.length === 0) return make("span", { class: "debug-items is-empty" }, "empty");
  const rows = items.map((value, position) =>
    make("li", { class: position === touched ? "is-touched" : null },
      make("span", { class: "position" }, String(position)),
      make("span", { class: "value" }, written(ITEMS[type], value)),
      position === touched ? make("small", {}, "last used") : null));
  const first = make("ol", { class: "debug-items" }, ...rows.slice(0, ITEMS_SHOWN));
  if (rows.length <= ITEMS_SHOWN) return first;
  const more = make("details", { class: "debug-more" },
    make("summary", {}, `and ${rows.length - ITEMS_SHOWN} more`),
    make("ol", { class: "debug-items" }, ...rows.slice(ITEMS_SHOWN)));
  // The marked item is never hidden.
  more.open = open || touched >= ITEMS_SHOWN;
  return make("div", { class: "debug-folded" }, first, more);
}
const DOING = {
  not_running: "Not running",
  running: "Running",
  paused: "Paused before",
  waiting: "Waiting",
  sound: "Playing",
  waiting_for_stacks: "Waiting for the stacks it sent a message to",
  asking: "Waiting for an answer in the console",
};

export class DebuggerPanel {
  #frame;
  #panel;
  #opened;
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
  #speed;
  #speedWords;
  #project = null;
  #live = null;
  #wasPaused = false;
  /** Whether the Pi can't be reached now. */
  #away = false;
  #slowed;

  /**
   * `blocks` is the block area. `fail(error)` shows what went wrong, `beforeStart()` saves the
   * blocks before Step starts a project, and `opened()` asks for it to be opened, for a breakpoint.
   * `slowed(seconds)` hears the wait before each block in slow motion, or null, whenever it
   * changes, so Rev can run at the same pace.
   */
  constructor(blocks, { fail, beforeStart, opened, slowed = () => {} }) {
    this.#opened = opened;
    this.#slowed = slowed;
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
      type: "button", class: "switch", role: "switch", "aria-checked": String(kept.get(SLOW_ON) === "true"),
      onclick: act(() => {
        const on = this.#slowSwitch.getAttribute("aria-checked") !== "true";
        kept.set(SLOW_ON, on);
        this.#slowSwitch.setAttribute("aria-checked", String(on));
        this.#slowed(this.slow);
        return this.#tellSlow();
      }),
    }, checkBox(), "Slow motion");
    const chosen = Number(kept.get(SLOW_SECONDS));
    const seconds = chosen >= SLOW_LEAST && chosen <= SLOW_MOST ? chosen : SLOW_START;
    this.#speedWords = make("output", { for: "slow-speed" });
    this.#speed = make("input", {
      type: "range", id: "slow-speed", min: SLOW_LEAST, max: SLOW_MOST, step: 0.1, value: seconds,
      oninput: () => {
        this.#sayHowSlow();
        this.#slowed(this.slow);
      },
      onchange: act(() => {
        kept.set(SLOW_SECONDS, this.#speed.value);
        return this.#tellSlow();
      }),
    });
    this.#sayHowSlow();
    const body = make("div", { class: "debug-body" },
      this.#state,
      make("div", { class: "row" }, this.#pause, this.#step, this.#stepOver, this.#stepOut, this.#carryOn),
      make("div", { class: "slow-motion" },
        this.#slowSwitch,
        make("label", { for: "slow-speed" }, "Wait before each block: ", this.#speedWords),
        this.#speed),
      make("h3", {}, "Variables"), this.#variables,
      make("h3", {}, "Blocks"), this.#stacks,
      make("h3", {}, "Timer"), this.#timer,
      make("h3", {}, "Breakpoints"), this.#marks);
    this.#frame = new SidePanel({ name: "debugger", title: "Debugger", body, shown: (open) => this.#openedOrClosed(open) });
    this.#panel = this.#frame.element;
    blocks.onBreakpoints((ids) => act(() => this.#keep(ids))());
    this.#slowed(this.slow);
    this.#draw();
  }

  /** Its frame, for the strip beside the blocks. */
  get frame() {
    return this.#frame;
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
    this.#draw();
  }

  /** When it opens or closes. */
  #openedOrClosed(open) {
    // Closing the debugger takes a running project out of slow motion, and opening it puts it back.
    this.#tellSlow().catch((error) => this.#fail(error));
    this.#slowed(this.slow);
    // Values that changed while it was closed don't pop when it opens.
    if (open) this.#shown = new Map();
    this.#draw();
  }

  /** Called with each live update about the open project's run, or nothing. */
  heard(live) {
    this.#hear(live ?? null, false);
  }

  /**
   * Called when the Pi can't be reached. Nobody knows what the run is doing, so it says nothing
   * about it, and its buttons are off until the next live update.
   */
  lost() {
    this.#hear(null, true);
  }

  #hear(live, away) {
    this.#away = away;
    this.#live = live;
    const paused = Boolean(live?.inside?.paused && live.inside.next_block);
    // Reaching a breakpoint opens the debugger, so the kid sees why everything stopped.
    if (paused && !this.#wasPaused && this.#panel.hidden) this.#opened();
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
    kept.setJson(BREAKPOINTS + this.#project, ids);
    this.#draw();
    if (this.#isRunning()) await post(`/api/runs/${this.#live.run}/breakpoints`, { blocks: ids });
  }

  #draw() {
    if (this.#panel.hidden) return;
    const inside = this.#isRunning() ? this.#live.inside : null;
    const paused = Boolean(inside?.paused);
    const next = inside?.next_block ?? null;
    let state = "Not running. Press Step to start your project one block at a time.";
    if (this.#away) {
      state = "I can't reach the Pi, so I can't tell what your project is doing. I'll keep trying.";
    } else if (paused && next) {
      const why = this.#blocks.breakpoints.includes(next) ? "Stopped at a breakpoint. " : "";
      state = `${why}Paused before: ${this.#words(next)}`;
    } else if (paused) {
      state = "Pausing. Each stack pauses when it finishes the block it's on.";
    } else if (inside) {
      state = "Running.";
    }
    this.#state.textContent = state;
    this.#pause.disabled = !inside || paused;
    this.#step.disabled = this.#away || !this.#project || (inside !== null && !(paused && next));
    this.#stepOver.disabled = !(paused && next);
    this.#stepOut.disabled = !(paused && next && inside?.can_step_out);
    this.#carryOn.disabled = !paused;
    this.#drawVariables(inside);
    this.#drawStacks(inside);
    let timer = this.#away ? "I can't tell right now." : "Not running.";
    if (inside) timer = `${inside.timer.toFixed(2)} seconds`;
    this.#timer.textContent = timer;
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
    const rows = variables.map(({ name, type, value, touched = null }) => {
      const list = type in ITEMS;
      const words = list ? JSON.stringify(value) : written(type, value);
      const shown = this.#shown.get(name);
      const draw = (cell) => {
        if (!list) cell.textContent = words;
        else cell.replaceChildren(listView(type, value, touched, cell.querySelector("details")?.open ?? false));
      };
      if (shown?.type === type) {
        if (shown.words !== words || shown.touched !== touched) draw(shown.cell);
        if (shown.words !== words) changed(shown.row);
        Object.assign(shown, { words, touched });
        return shown.row;
      }
      const cell = make("dd", { class: list ? "is-list" : null });
      draw(cell);
      const row = make("div", {}, make("dt", {}, name, make("small", {}, ` ${TYPES[type] ?? type}`)), cell);
      this.#shown.set(name, { type, words, touched, row, cell });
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
        // The inputs on one line, then each list input with its items, as a list variable has.
        const plain = inputs.filter(({ type }) => !(type in ITEMS))
          .map(({ name: input, type, value }) => `${input} = ${written(type, value)}`);
        const lists = inputs.filter(({ type }) => type in ITEMS).map(({ name: input, type, value, touched = null }) =>
          make("small", { class: "debug-input" }, `${input}, a ${TYPES[type]}`, listView(type, value, touched, false)));
        return make("li", {},
          make("span", { class: "item" },
            make("strong", {}, `In ${name}`),
            inputs.length === 0 ? make("small", {}, "No inputs") : null,
            plain.length > 0 ? make("small", {}, plain.join(", ")) : null,
            ...lists,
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
  const ids = kept.json(BREAKPOINTS + id);
  return Array.isArray(ids) ? ids.filter((found) => typeof found === "string") : [];
}
