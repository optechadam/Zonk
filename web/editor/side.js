// The right of the blocks: a strip of sideways buttons, and the panels they open. One panel is
// open at a time, beside the strip: the debugger, the lessons, and more later. The choice and
// each panel's width are kept in this browser.

import { make } from "./page.js";
import { Resizer } from "./resize.js";

const OPEN = "zonk-side";
/** A panel's width: the least, and to start. The most is part of the room beside the blocks. */
const NARROWEST = 260;
const STARTING = 340;
const WIDEST_SHARE = 0.7;
/** The sign on a strip button: it points the way its panel goes. */
const TO_OPEN = "M15 5l-7 7 7 7";
const TO_CLOSE = "M9 5l7 7-7 7";

/** An arrow, drawn with lines. */
export function sign(path) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const line = document.createElementNS("http://www.w3.org/2000/svg", "path");
  line.setAttribute("d", path);
  svg.append(line);
  return svg;
}

/**
 * A panel on the right: a title strip that can be dragged to change its width, any `tools`
 * beside the title, and a `body` that scrolls under it. `name` makes its IDs, such as
 * `debugger-panel` and `debugger-title`. `shown(open)` is called when it opens or closes.
 */
export class SidePanel {
  #panel;
  #width;
  #shown;

  constructor({ name, title, tools = [], body, shown = () => {} }) {
    this.name = name;
    this.title = title;
    this.#shown = shown;
    const edge = make("div", { id: `${name}-edge`, class: "side-edge", "aria-label": `${title} size` });
    body.classList.add("side-body");
    // The edge lies under the title, so the whole title is easy to grab.
    this.#panel = make("section", { id: `${name}-panel`, class: "side-panel", "aria-labelledby": `${name}-title`, hidden: "" },
      make("div", { class: "side-head" }, edge, make("h2", { id: `${name}-title` }, title), ...tools),
      body);
    this.#width = new Resizer({
      panel: this.#panel,
      edge,
      size: "width",
      key: `zonk-${name}-size`,
      least: NARROWEST,
      most: () => Math.round((this.#panel.parentElement?.clientWidth || NARROWEST) * WIDEST_SHARE),
      starting: () => STARTING,
      isOpen: () => this.isOpen,
    });
  }

  get element() {
    return this.#panel;
  }

  get isOpen() {
    return !this.#panel.hidden;
  }

  /** Opens or closes it. The strip decides which one is open. */
  show(open) {
    const was = this.isOpen;
    this.#panel.hidden = !open;
    if (open) this.#width.fit();
    if (was !== open) this.#shown(open);
  }
}

/** The strip of buttons at the right edge, and the panels beside it. */
export class Side {
  #strip;
  #place;
  /** Each panel and its button, by name. */
  #panels = new Map();
  #open = null;

  /** `place` is where the panels and the strip go, after what is in it already. */
  constructor(place) {
    this.#place = place;
    this.#strip = make("nav", { id: "side-strip", "aria-label": "Panels" });
    place.append(this.#strip);
  }

  /** Adds a panel, with a sideways button on the strip. `id` is the button's. */
  add(panel, { id, needsProject = false }) {
    const button = make("button", {
      type: "button",
      id,
      class: `side-button${needsProject ? " needs-project" : ""}`,
      "aria-controls": panel.element.id,
      "aria-expanded": "false",
      onclick: () => this.toggle(panel.name),
    }, sign(TO_OPEN), make("span", {}, panel.title));
    button.disabled = needsProject;
    this.#panels.set(panel.name, { panel, button });
    this.#strip.append(button);
    this.#place.insertBefore(panel.element, this.#strip);
  }

  /** The name of the open panel, or null. */
  get open() {
    return this.#open;
  }

  /** Opens a panel by name and closes the others, or closes them all with null. */
  show(name, { keep = true } = {}) {
    const found = this.#panels.get(name);
    const wanted = found && !found.button.disabled ? name : null;
    this.#open = wanted;
    for (const [each, { panel, button }] of this.#panels) {
      const open = each === wanted;
      button.setAttribute("aria-expanded", String(open));
      button.title = open ? `Close the ${panel.title.toLowerCase()}` : "";
      button.querySelector("path").setAttribute("d", open ? TO_CLOSE : TO_OPEN);
      if (!open) panel.show(false);
    }
    found?.panel.show(wanted !== null);
    if (keep) localStorage.setItem(OPEN, wanted ?? "");
  }

  toggle(name) {
    this.show(this.#open === name ? null : name);
  }

  /** Opens the panel that was open last in this browser. */
  restore() {
    this.show(localStorage.getItem(OPEN) || null, { keep: false });
  }

  /** Closes a panel that can't stay open, such as the debugger with no project, but keeps the choice. */
  close(name) {
    if (this.#open === name) this.show(null, { keep: false });
  }
}
