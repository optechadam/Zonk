// The tune grid. Up is higher, right is later, and a longer bar is a longer note.

import { page, post } from "./api.js";
import { button, dialog, make } from "./page.js";

/** The notes a tune can have, highest first, because higher notes are drawn higher. */
export const NOTES = [];

/** Takes the notes from the server's list of blocks, which has them lowest first. */
export function useNotes(lowestFirst) {
  NOTES.splice(0, NOTES.length, ...[...lowestFirst].reverse());
}
/** Squares are half a beat, and a tune is up to 64 beats. */
export const SQUARES = 128;
const MOST_TUNES = 50;
const SIZE = 44;

/** Reads a tune such as `E4:1 R:0.5`. Returns notes with their squares, or `null`. */
export function readNotes(text) {
  const notes = [];
  let at = 0;
  for (const part of text.split(/\s+/).filter(Boolean)) {
    const [name, beats, ...rest] = part.split(":");
    const squares = Number(beats) * 2;
    if (rest.length > 0 || !beats || !Number.isInteger(squares) || squares < 1) return null;
    const note = name.toUpperCase();
    if (note !== "R") {
      if (!NOTES.includes(note)) return null;
      notes.push({ note, at, squares });
    }
    at += squares;
  }
  return at <= SQUARES ? notes : null;
}

/** Writes notes as text, with rests for the empty squares between them. */
export function writeNotes(notes) {
  const parts = [];
  let at = 0;
  for (const { note, at: start, squares } of [...notes].sort((a, b) => a.at - b.at)) {
    if (start > at) parts.push(`R:${(start - at) / 2}`);
    parts.push(`${note}:${squares / 2}`);
    at = start + squares;
  }
  return parts.join(" ");
}

/** Puts a note in, and cuts or removes whatever it lands on: a buzzer plays one note at a time. */
export function place(notes, added) {
  const end = Math.min(added.at + added.squares, SQUARES);
  const others = notes.flatMap((other) => {
    const otherEnd = other.at + other.squares;
    if (otherEnd <= added.at || other.at >= end) return [other];
    return other.at < added.at ? [{ ...other, squares: added.at - other.at }] : [];
  });
  return [...others, { ...added, squares: end - added.at }].sort((a, b) => a.at - b.at);
}

const noteAt = (notes, note, at) =>
  notes.find((found) => found.note === note && at >= found.at && at < found.at + found.squares);
const show = (note) => note.replace("#", "♯");
const beats = (squares) => `${squares / 2} ${squares === 2 ? "beat" : "beats"}`;

/** Draws the grid. `changed` is called with the notes after each change. */
export class Grid {
  #notes;
  #changed;
  #row = NOTES.indexOf("C4");
  #square = 0;
  #bars;
  #cursor;
  #says = make("p", { class: "grid-says", role: "status" });

  constructor(notes, changed) {
    this.#notes = notes;
    this.#changed = changed;
    this.#bars = make("div", { class: "grid-bars" });
    this.#cursor = make("div", { class: "grid-cursor" });
    const names = NOTES.map((note) =>
      make("div", { class: note.includes("#") ? "is-sharp" : "" }, show(note)));
    const numbers = Array.from({ length: SQUARES / 2 }, (_, beat) => make("div", {}, `${beat + 1}`));
    this.surface = make(
      "div",
      {
        class: "grid-surface",
        tabindex: 0,
        role: "application",
        "aria-label":
          "Tune grid. Arrow keys move. Enter adds or removes a note. Shift and left or right change its length.",
        onkeydown: (event) => this.#key(event),
        onpointerdown: (event) => this.#press(event),
      },
      ...NOTES.map((note) => make("div", { class: note.includes("#") ? "grid-row is-sharp" : "grid-row" })),
      this.#bars,
      this.#cursor,
    );
    this.scroller = make("div", { class: "grid-scroller" },
      make("div", { class: "grid-corner" }, "Beat"),
      make("div", { class: "grid-beats", "aria-hidden": "true" }, ...numbers),
      make("div", { class: "grid-names", "aria-hidden": "true" }, ...names),
      this.surface);
    const move = (words, by) => button(words, () => {
      this.scroller.scrollBy({ left: by * SIZE * 8 });
    });
    this.element = make("div", {}, this.scroller,
      make("div", { class: "row" }, move("Earlier", -1), move("Later", 1), this.#says));
    this.#draw();
  }

  /** Shows the middle of the piano, or the first notes there are. Call it once it is on the page. */
  scrollToNotes() {
    const row = NOTES.indexOf(this.#notes[0]?.note ?? "C5");
    this.scroller.scrollTop = Math.max(0, (row - 3) * SIZE);
  }

  set notes(notes) {
    this.#notes = notes;
    this.#draw();
  }

  #change(notes) {
    this.#notes = notes;
    this.#draw();
    this.#changed(notes);
  }

  #draw() {
    this.#bars.replaceChildren(...this.#notes.map(({ note, at, squares }) =>
      make("div", {
        class: "grid-note",
        style: `top:${NOTES.indexOf(note) * SIZE}px;left:${at * SIZE}px;width:${squares * SIZE}px`,
      }, show(note))));
    this.#cursor.style.top = `${this.#row * SIZE}px`;
    this.#cursor.style.left = `${this.#square * SIZE}px`;
  }

  #spot(event) {
    const box = this.surface.getBoundingClientRect();
    const within = (value, most) => Math.max(0, Math.min(most - 1, Math.floor(value / SIZE)));
    return {
      row: within(event.clientY - box.top, NOTES.length),
      square: within(event.clientX - box.left, SQUARES),
    };
  }

  /** A tap adds or removes a note. Dragging sideways sets how long it is. */
  #press(event) {
    if (event.button !== 0) return;
    const { row, square } = this.#spot(event);
    [this.#row, this.#square] = [row, square];
    const note = NOTES[row];
    const before = this.#notes;
    const old = noteAt(before, note, square);
    const start = old ?? { note, at: square, squares: 1 };
    const others = before.filter((other) => other !== old);
    let moved = false;
    if (!old) this.#change(place(others, start));
    this.surface.setPointerCapture(event.pointerId);
    const drag = (move) => {
      const { square: to } = this.#spot(move);
      if (to !== square) moved = true;
      if (!moved) return;
      this.#change(place(others, { ...start, squares: Math.max(1, to - start.at + 1) }));
    };
    const stop = (type) => {
      this.surface.removeEventListener("pointermove", drag);
      this.surface.removeEventListener("pointerup", finish);
      this.surface.removeEventListener("pointercancel", cancel);
      if (type === "up" && old && !moved) this.#change(others);
      // The browser took over to scroll, so it wasn't meant as a note.
      if (type === "cancel") this.#change(before);
    };
    const finish = () => stop("up");
    const cancel = () => stop("cancel");
    this.surface.addEventListener("pointermove", drag);
    this.surface.addEventListener("pointerup", finish);
    this.surface.addEventListener("pointercancel", cancel);
  }

  #key(event) {
    const moves = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
    const move = moves[event.key];
    const note = () => NOTES[this.#row];
    const here = noteAt(this.#notes, note(), this.#square);
    if (move && event.shiftKey && move[1] !== 0) {
      if (!here) return;
      const squares = Math.max(1, here.squares + move[1]);
      this.#square = here.at;
      this.#change(place(this.#notes.filter((other) => other !== here), { ...here, squares }));
    } else if (move) {
      this.#row = Math.max(0, Math.min(NOTES.length - 1, this.#row + move[0]));
      this.#square = Math.max(0, Math.min(SQUARES - 1, this.#square + move[1]));
      this.#draw();
      this.#cursor.scrollIntoView({ block: "nearest", inline: "nearest" });
    } else if (event.key === "Enter" || event.key === " ") {
      this.#change(here
        ? this.#notes.filter((other) => other !== here)
        : place(this.#notes, { note: note(), at: this.#square, squares: 1 }));
    } else if (event.key === "Delete" || event.key === "Backspace") {
      if (here) this.#change(this.#notes.filter((other) => other !== here));
    } else {
      return;
    }
    event.preventDefault();
    const now = noteAt(this.#notes, note(), this.#square);
    const beat = `${show(note())}, beat ${this.#square / 2 + 1}`;
    this.#says.textContent = now ? `${beat}: a note for ${beats(now.squares)}` : `${beat}: empty`;
  }
}

/** A name that no other tune has. */
export function freeName(list, wanted = "tune") {
  const taken = new Set(list.map((tune) => tune.name.toLowerCase()));
  let number = 1;
  while (taken.has(`${wanted} ${number}`)) number += 1;
  return `${wanted} ${number}`;
}

/**
 * Opens the grid for one tune, or for a new one. `at` is the block and socket it plays on.
 * Returns the tune, `{ remove: true }`, or nothing.
 */
export async function editTune(list, tune, at) {
  if (!tune && list.length >= MOST_TUNES) {
    await dialog("That's a lot of tunes", (close) => [
      make("p", {}, `A project can have ${MOST_TUNES} tunes. Delete one first.`),
      make("div", { class: "row" }, button("OK", () => close(), "z-stop")),
    ]);
    return undefined;
  }
  let notes = readNotes(tune?.notes ?? "") ?? [];
  const problem = make("p", { class: "problem", role: "alert" });
  const name = make("input", { id: "tune-name", maxlength: 40, autocomplete: "off" });
  name.value = tune?.name ?? freeName(list);
  const tempo = make("input", { id: "tune-tempo", type: "number", min: 20, max: 500, value: 120 });
  const text = make("textarea", { id: "tune-text", rows: 2, spellcheck: "false" });
  text.value = tune?.notes ?? "";
  const grid = new Grid(notes, (changed) => {
    notes = changed;
    text.value = writeNotes(notes);
    problem.textContent = "";
  });
  const understood = () => {
    const read = readNotes(text.value);
    problem.textContent = read
      ? ""
      : "I can't read these notes. They look like E4:1 R:0.5, and 64 beats is the most.";
    return read;
  };
  text.addEventListener("input", () => {
    const read = understood();
    if (read) {
      notes = read;
      grid.notes = read;
    }
  });
  const stop = () => post("/api/tune/stop", { page });
  const play = async () => {
    problem.textContent = "";
    try {
      await post("/api/tune/play", {
        page, ...at, notes: writeNotes(notes), tempo: Number(tempo.value) || 120,
      });
    } catch (error) {
      problem.textContent = error.message;
    }
  };
  const answer = await dialog(tune ? "Change your tune" : "Make a tune", (close) => {
    const done = () => {
      const words = name.value.trim();
      const same = (other) => other.id !== tune?.id && other.name.toLowerCase() === words.toLowerCase();
      if (!words) problem.textContent = "Give your tune a name.";
      else if (list.some(same)) problem.textContent = `You already have a tune called ${words}.`;
      else if (understood()) close({ name: words, notes: writeNotes(notes) });
    };
    setTimeout(() => grid.scrollToNotes());
    return [
      make("div", { class: "row" },
        make("label", { for: "tune-name" }, "Name"), name,
        make("label", { for: "tune-tempo" }, "Try it at"), tempo, "beats per minute"),
      grid.element,
      make("details", {},
        make("summary", {}, "Notes as text"),
        make("label", { for: "tune-text" }, "Copy these, or type your own. R is a rest."),
        text),
      problem,
      make("div", { class: "row" },
        button("Play", play),
        button("Stop playing", () => stop().catch(() => {})),
        make("span", { class: "gap" }),
        tune ? button("Delete tune", () => close({ remove: true })) : null,
        button("Cancel", () => close()),
        button("Save tune", done, "z-stop")),
    ];
  }, { wide: true });
  // The tune may still be playing, and the buzzer is needed for the project.
  stop().catch(() => {});
  return answer;
}
