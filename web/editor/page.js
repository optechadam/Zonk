// Small helpers for building the page. Text from kids always goes in as text, never as HTML.

/** Makes an element. `on...` settings are listeners, and the rest are attributes. */
export function make(tag, settings = {}, ...inside) {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(settings)) {
    if (name.startsWith("on")) element.addEventListener(name.slice(2), value);
    else if (value === true) element.setAttribute(name, "");
    else if (value !== false && value !== null && value !== undefined) element.setAttribute(name, value);
  }
  element.append(...inside.filter((part) => part !== null && part !== undefined));
  return element;
}

export const button = (words, onclick, look = "z-plain") =>
  make("button", { type: "button", class: `z-btn ${look}`, onclick }, words);

/** How many dialogs have opened, so each heading has its own id. */
let dialogs = 0;

/** Opens a dialog. `fill(close)` gives what goes in it. Returns what `close` was given. */
export function dialog(title, fill, { wide = false } = {}) {
  return new Promise((done) => {
    let answer;
    const close = (value) => {
      answer = value;
      box.close();
    };
    // Dialogs open on top of each other, and each is named by its own heading.
    dialogs += 1;
    const titleId = `dialog-title-${dialogs}`;
    const heading = make("h2", { id: titleId }, title);
    // A press outside closes it like Escape does, never like OK. Both the press and the
    // letting go must be outside, so dragging out of a name being picked doesn't close it.
    let pressedOutside = false;
    const outside = (event) => {
      if (event.target !== box) return false;
      const edge = box.getBoundingClientRect();
      return event.clientX < edge.left || event.clientX > edge.right
        || event.clientY < edge.top || event.clientY > edge.bottom;
    };
    const box = make(
      "dialog",
      {
        class: wide ? "box is-wide" : "box",
        "aria-labelledby": titleId,
        onclose() {
          box.remove();
          done(answer);
        },
        // Keys typed here are not for the blocks behind it.
        onkeydown: (event) => event.stopPropagation(),
        onpointerdown: (event) => {
          pressedOutside = outside(event);
        },
        onclick: (event) => {
          if (pressedOutside && outside(event)) box.close();
          pressedOutside = false;
        },
      },
      heading,
    );
    box.append(...[fill(close)].flat());
    document.body.append(box);
    box.showModal();
    const first = box.querySelector("[autofocus]");
    first?.focus();
    // Typing replaces a suggested name.
    first?.select?.();
  });
}

/** Asks for some words. Returns them, or `null`. */
/** The longest name a project can have, as the Pi's store allows. A test keeps the two the same. */
export const LONGEST_NAME = 40;

export function askFor(title, { value = "", label = "Name", done = "OK", most = LONGEST_NAME, check } = {}) {
  return dialog(title, (close) => {
    const input = make("input", { id: "answer", maxlength: most, autofocus: true, autocomplete: "off" });
    input.value = value;
    const problem = make("p", { class: "problem", role: "alert" });
    return make(
      "form",
      {
        async onsubmit(event) {
          event.preventDefault();
          const words = input.value.trim();
          if (!words) {
            problem.textContent = "Type something first.";
            return;
          }
          const wrong = await check?.(words);
          if (wrong) problem.textContent = wrong;
          else close(words);
        },
      },
      make("label", { for: "answer" }, label),
      input,
      problem,
      make("div", { class: "row" },
        make("button", { class: "z-btn z-stop" }, done),
        button("Cancel", () => close(null))),
    );
  }).then((words) => words ?? null);
}

/** Asks a yes or no question. */
export function confirmWith(title, words, yes, { careful = false } = {}) {
  return dialog(title, (close) => {
    const cancel = button("Cancel", () => close(false));
    // What can't be undone is never the choice that Enter takes.
    if (careful) cancel.autofocus = true;
    return [
      make("p", {}, words),
      make("div", { class: "row" }, button(yes, () => close(true), careful ? "z-plain" : "z-stop"), cancel),
    ];
  }).then(Boolean);
}

/** A date and time in words, for a Pi that may not know the date. */
export function when({ time, sure }) {
  const words = new Date(time * 1000).toLocaleString(undefined, {
    weekday: "short", month: "short", day: "numeric", hour: "numeric", minute: "2-digit",
  });
  return sure ? words : `${words} (the Pi's clock may be wrong)`;
}

/** The closest box around an element that scrolls up and down, if any. */
function scrollerOf(element) {
  for (let box = element.parentElement; box && box !== document.body; box = box.parentElement) {
    const { overflowY } = getComputedStyle(box);
    if ((overflowY === "auto" || overflowY === "scroll") && box.scrollHeight > box.clientHeight) return box;
  }
  return null;
}

/**
 * Scrolls the closest box that scrolls until an element is in sight: only as far as needed, or
 * until it is in the middle. Unlike scrollIntoView, it never moves the page around the box.
 */
export function bringIntoSight(element, { middle = false } = {}) {
  const box = scrollerOf(element);
  if (!box) return;
  const inner = element.getBoundingClientRect();
  const outer = box.getBoundingClientRect();
  if (middle) box.scrollTop += (inner.top + inner.bottom) / 2 - (outer.top + outer.bottom) / 2;
  else if (inner.top < outer.top) box.scrollTop += inner.top - outer.top;
  else if (inner.bottom > outer.bottom) box.scrollTop += Math.min(inner.bottom - outer.bottom, inner.top - outer.top);
}
