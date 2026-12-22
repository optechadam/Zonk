// An edge that changes a panel's size: drag it, or focus it and use the arrow keys, Home and End.
// The size is kept in this browser. The side panels and the console both grow away from the edge
// of the page they sit on, so the arrow that points into the page makes them bigger.

import { kept } from "./kept.js";

/** How much one press of an arrow key changes the size. */
const STEP = 40;

const SIDES = {
  // A panel on the right grows to the left.
  width: { orientation: "vertical", bigger: "ArrowLeft", smaller: "ArrowRight", at: "clientX", near: "left", far: "right" },
  // A panel at the bottom grows upwards.
  height: { orientation: "horizontal", bigger: "ArrowUp", smaller: "ArrowDown", at: "clientY", near: "top", far: "bottom" },
};

/**
 * Makes `edge` change the `size` ("width" or "height") of `panel`. `key` is the name the size is
 * kept under in this browser. `least` is the smallest size; `most()` and `starting()` are worked out
 * each time, from the room there is then. `isOpen()` says whether it is showing, so a change to
 * the window's size fits it to the new room.
 */
export class Resizer {
  #panel;
  #edge;
  #size;
  #side;
  #key;
  #least;
  #most;
  #starting;

  constructor({ panel, edge, size, key, least, most, starting, isOpen }) {
    this.#panel = panel;
    this.#edge = edge;
    this.#size = size;
    this.#side = SIDES[size];
    this.#key = key;
    this.#least = least;
    this.#most = () => Math.max(least, most());
    this.#starting = starting;
    edge.setAttribute("role", "separator");
    edge.setAttribute("tabindex", "0");
    edge.setAttribute("aria-orientation", this.#side.orientation);
    edge.setAttribute("aria-valuemin", String(least));
    edge.addEventListener("keydown", (event) => this.#pressed(event));
    edge.addEventListener("pointerdown", (event) => this.#grab(event));
    addEventListener("resize", () => {
      if (isOpen()) this.fit();
    });
  }

  /** Gives the panel the size it was given in this browser, or the starting size, as far as it fits. */
  fit() {
    this.#set(Number(kept.get(this.#key)) || this.#starting());
  }

  /** Sets the size, as far as it fits, and returns the size it got. */
  #set(wanted) {
    const most = this.#most();
    const size = Math.round(Math.min(Math.max(wanted, this.#least), most));
    this.#panel.style[this.#size] = `${size}px`;
    this.#edge.setAttribute("aria-valuemax", String(most));
    this.#edge.setAttribute("aria-valuenow", String(size));
    return size;
  }

  #keep(wanted) {
    kept.set(this.#key, this.#set(wanted));
  }

  #pressed(event) {
    const now = this.#panel.getBoundingClientRect()[this.#size];
    const { bigger, smaller } = this.#side;
    const sizes = { [bigger]: now + STEP, [smaller]: now - STEP, Home: this.#least, End: this.#most() };
    if (!(event.key in sizes)) return;
    event.preventDefault();
    this.#keep(sizes[event.key]);
  }

  #grab(event) {
    event.preventDefault();
    const edge = this.#edge;
    const { at, near, far } = this.#side;
    edge.setPointerCapture(event.pointerId);
    const box = this.#panel.getBoundingClientRect();
    // Keeps the spot that was grabbed under the pointer.
    const into = event[at] - box[near];
    const move = (moved) => this.#keep(box[far] - (moved[at] - into));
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
