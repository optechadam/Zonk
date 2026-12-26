// The user guide as lessons, and teachers' pathways of lessons in tabs: in a panel beside the
// blocks, and on a page of its own. Each lesson is HTML that the Pi made, from a section of the
// guide or a teacher's note, with anything a note had as HTML turned into text, so it can go in
// as HTML.
//
// Where the lessons are is one place, as in an address: a guide lesson's name, such as
// "hello-zonk", or a pathway's, a tab's and a lesson's, such as "club-week/day-one/lights", or
// "club-week/day-one" for the tab's list, or "club-week/" for its first tab's. Links in a
// pathway's lessons are written the same way.

import { get, post } from "./api.js";
import { kept } from "./kept.js";
import { bringIntoSight, button, make } from "./page.js";
import { namesPart } from "./pointer.js";
import { SidePanel, sign } from "./side.js";

/** The lesson open in the panel, kept in this browser. */
const PLACE = "lesson";
/** A box with an arrow out of it. */
const POP_OUT = "M14 4h6v6M20 4l-9 9M18 14v5H5V6h5";

let loading = null;
/** The lessons, asked for once. */
function load() {
  loading ??= get("/api/lessons").catch((error) => {
    loading = null;
    throw error;
  });
  return loading;
}

let listing = null;
/** The Zonk guide and the pathways, asked for once. */
function loadList() {
  listing ??= get("/api/pathways").catch((error) => {
    listing = null;
    throw error;
  });
  return listing;
}

const pathways = new Map();
/** One pathway's tabs and lessons, asked for once. */
function loadPathway(id) {
  if (!pathways.has(id)) {
    pathways.set(id, get(`/api/pathways/${encodeURIComponent(id)}`).catch((error) => {
      pathways.delete(id);
      throw error;
    }));
  }
  return pathways.get(id);
}

/**
 * Shows the list of lessons in `place`, or one lesson. `moved(slug)` hears which one is shown.
 * `draw(element, project)` draws a sample as blocks and gives back what puts them away; without
 * it, samples stay text. `pointer` rings the parts of the editor a lesson names: its
 * `show(words)` says whether the part could be seen, and `hide()` takes the ring away. Without
 * it, the names are only words. `start(lesson)` makes a new project from the blocks a pathway's
 * lesson brings, and gives back what to say about it; without it, such a lesson has no button.
 */
export class LessonView {
  #place;
  #moved;
  #draw;
  #pointer;
  #start;
  #slug = null;
  /** What puts away the blocks of each sample shown. */
  #putAway = [];
  /** The numbered list being stepped through, and its step, or null. */
  #stepping = null;
  /** Says where the ring went, or that the part isn't on the page. */
  #said = make("p", { class: "lesson-said z-unseen", role: "status" });

  constructor(place, { moved = () => {}, draw = null, pointer = null, start = null } = {}) {
    this.#place = place;
    this.#moved = moved;
    this.#draw = draw;
    this.#pointer = pointer;
    this.#start = start;
  }

  /** Takes the ring away and stops stepping, as when the lessons close. */
  leave() {
    this.#stopSteps();
    this.#pointer?.hide();
  }

  /** The place shown: a lesson, a tab's list, or null for the Zonk guide's list. */
  get slug() {
    return this.#slug;
  }

  /**
   * Shows the lessons at a place: a lesson, or a list of lessons. A place that isn't there, or
   * null, shows the Zonk guide's list.
   */
  async show(place) {
    let book;
    try {
      book = await this.#book(place);
    } catch (error) {
      this.#place.replaceChildren(
        make("p", { class: "problem", role: "alert" }, `I can't get the lessons. ${error.message}`),
        button("Try again", () => this.show(place)));
      return;
    }
    const at = book.lessons.findIndex((lesson) => lesson.slug === book.lesson);
    this.#slug = at < 0 ? book.listPlace : book.placeOf(book.lessons[at].slug);
    this.leave();
    this.#stepping = null;
    for (const putAway of this.#putAway.splice(0)) putAway();
    if (at < 0) this.#drawList(book);
    else this.#drawLesson(book, at);
    this.#place.scrollTop = 0;
    this.#moved(this.#slug);
    // Blocks are measured as they are drawn, so they wait until the lesson is on the page.
    for (const figure of this.#place.querySelectorAll("figure.lesson-blocks[data-blocks]")) {
      this.#drawSample(figure);
    }
  }

  /** Shows a sample as blocks in place of its text. If they can't be drawn, the text stays. */
  async #drawSample(figure) {
    if (!this.#draw) return;
    const area = make("div", { class: "lesson-blocks-drawn", inert: true });
    figure.prepend(area);
    try {
      const putAway = await this.#draw(area, JSON.parse(figure.dataset.blocks));
      // Another lesson may have opened while they were drawn.
      if (!figure.isConnected) {
        putAway();
        return;
      }
      this.#putAway.push(putAway);
      figure.classList.add("is-drawn");
      figure.querySelector("pre")?.classList.add("z-unseen");
    } catch (error) {
      console.error(error);
      area.remove();
    }
  }

  /**
   * The lessons at a place, as a book: its lessons, the words above and below their list, the
   * picker and tabs to show at the top, and how to name the place of each lesson and the list.
   */
  async #book(place) {
    const [guide, list] = await Promise.all([load(), loadList()]);
    const [pathwaySlug, tabSlug, lessonSlug] = (place ?? "").split("/");
    const entry = tabSlug === undefined ? null : list.find((pathway) => pathway.slug === pathwaySlug);
    const pathway = entry && await loadPathway(entry.id);
    // No tab, as when a pathway is picked, is its first.
    const at = !pathway ? -1 : tabSlug ? pathway.tabs.findIndex((tab) => tab.slug === tabSlug) : 0;
    if (at < 0) {
      // The Zonk guide, also when the pathway or tab asked for has gone.
      const lesson = tabSlug === undefined ? place : null;
      return { ...guide, top: this.#top(list, null), lesson, listPlace: null, placeOf: (slug) => slug };
    }
    const tab = pathway.tabs[at];
    const listPlace = `${entry.slug}/${tab.slug}`;
    return {
      lessons: tab.lessons,
      intro: (at === 0 ? pathway.intro : "") + tab.intro,
      footer: "",
      top: this.#top(list, entry, pathway, tab),
      lesson: lessonSlug ?? null,
      listPlace,
      placeOf: (slug) => `${listPlace}/${slug}`,
    };
  }

  /**
   * What goes above the lessons when there are pathways: a picker for the Zonk guide or a
   * pathway, and the chosen pathway's tabs. Nothing when there are none.
   */
  #top(list, entry, pathway = null, tab = null) {
    if (list.length < 2) return null;
    const picker = make("select", {
      class: "lesson-picker",
      onchange: (event) => this.show(event.target.value ? `${event.target.value}/` : null),
    }, ...list.map((other) => make("option", {
      value: other.slug ?? "",
      selected: (other.slug ?? null) === (entry?.slug ?? null),
    }, other.title)));
    const top = make("div", { class: "lesson-head" }, make("label", { class: "lesson-from" }, "Lessons from", picker));
    if (entry?.missing.length) {
      top.append(make("p", { class: "lesson-needs" },
        `This pathway needs modules this Pi hasn't got: ${entry.missing.join(", ")}.`));
    }
    if (pathway && pathway.tabs.length > 1) {
      top.append(make("nav", { class: "lesson-tabs", "aria-label": "Tabs" }, ...pathway.tabs.map((other) => {
        const pick = button(other.title, () => this.show(`${entry.slug}/${other.slug}`), "z-plain lesson-tab");
        if (other === tab) pick.setAttribute("aria-current", "true");
        return pick;
      })));
    }
    return top;
  }

  #drawList(book) {
    const list = make("ol", { class: "lesson-list" }, ...book.lessons.map((lesson) =>
      make("li", {}, button(lesson.title, () => this.show(book.placeOf(lesson.slug)), "z-plain lesson-pick"))));
    this.#place.replaceChildren(...[book.top, book.intro && this.#text(book.intro), list,
      book.footer && this.#text(book.footer, "lesson-footer")].filter(Boolean));
  }

  #drawLesson(book, at) {
    const lesson = book.lessons[at];
    const before = book.lessons[at - 1];
    const after = book.lessons[at + 1];
    const title = make("h2", { class: "lesson-title", tabindex: "-1" }, lesson.title);
    const go = (other, words) => other ? button(`${words}: ${other.title}`, () => this.show(book.placeOf(other.slug))) : null;
    this.#place.replaceChildren(...[book.top,
      make("div", { class: "lesson-top" }, button("All lessons", () => this.show(book.listPlace)),
        make("span", { class: "lesson-count" }, `Lesson ${at + 1} of ${book.lessons.length}`)),
      make("article", { class: "lesson" }, title, this.#text(lesson.html), this.#starter(lesson), this.#said),
      make("nav", { class: "lesson-turn", "aria-label": "Other lessons" }, go(before, "Back"), go(after, "Next"))].filter(Boolean));
    title.focus({ preventScroll: true });
  }

  /**
   * The button that makes a new project from the blocks a lesson brings, or nothing. It is always
   * a new project, so the one that is open stays as it is.
   */
  #starter(lesson) {
    if (!lesson.starter || !this.#start) return null;
    const starter = button("Start from this project", async () => {
      starter.disabled = true;
      try {
        this.#say(await this.#start(lesson), starter, true);
      } catch (error) {
        this.#say(`I couldn't make the project. ${error.message}`, starter, true);
      } finally {
        starter.disabled = false;
      }
    });
    return make("p", { class: "lesson-start" }, starter);
  }

  /** Zonk's own HTML. Links to a lesson open it here, and links to the web open a new tab. */
  #text(html, look = "") {
    const text = make("div", { class: `lesson-text ${look}`.trim() });
    text.innerHTML = html;
    for (const link of text.querySelectorAll("a[href]")) {
      const to = link.getAttribute("href");
      if (to.startsWith("#")) {
        link.addEventListener("click", (event) => {
          event.preventDefault();
          this.show(to.slice(1));
        });
      } else {
        link.target = "_blank";
        link.rel = "noopener noreferrer";
        link.title = "Needs the internet";
      }
    }
    if (this.#pointer) {
      this.#showParts(text);
      for (const list of text.querySelectorAll(":scope > ol")) this.#offerSteps(list);
    }
    return text;
  }

  /** Makes each part of the editor the text names in bold a button that rings it. */
  #showParts(text) {
    for (const bold of text.querySelectorAll("strong")) {
      const words = bold.textContent;
      if (!namesPart(words) || bold.closest("a, button")) continue;
      const part = make("button", { type: "button", class: "lesson-part", title: "Show me where" }, bold.cloneNode(true));
      part.addEventListener("click", () => this.#point(part));
      bold.replaceWith(part);
    }
  }

  /** Rings the part a button in the text names, and says so. */
  #point(part) {
    const words = part.textContent.trim().replace(/[:.]$/, "");
    const found = this.#pointer.show(words);
    this.#say(found ? `${words} has a ring around it.` : `${words} isn't on the page right now, so I can't show you where it is.`,
      part, !found);
  }

  /** Says something under the words it is about. Only screen readers hear it, unless `seen`. */
  #say(words, near, seen = false) {
    this.#said.textContent = words;
    this.#said.classList.toggle("z-unseen", !seen);
    const holder = near?.closest("li, td, th");
    if (holder) holder.append(this.#said);
    else (near?.closest("p") ?? near)?.after(this.#said);
  }

  /** Lets a numbered list be gone through one step at a time, with Back and Next. */
  #offerSteps(list) {
    const items = [...list.children];
    if (items.length < 2) return;
    const start = button("Show me step by step", () => this.#step(list, 0), "z-plain lesson-steps-start");
    const back = button("Back", () => this.#step(list, this.#stepping.at - 1));
    back.dataset.go = "back";
    const next = button("Next", () => {
      const at = this.#stepping.at + 1;
      if (at < items.length) this.#step(list, at);
      else this.#stopSteps({ focus: true });
    });
    next.dataset.go = "next";
    const count = make("span", { class: "lesson-steps-count" });
    const bar = make("div", { class: "lesson-steps", role: "group", "aria-label": "Steps", hidden: true }, back, count, next);
    list.before(start);
    list.after(bar);
    list.lessonSteps = { start, bar, back, next, count };
    for (const [at, item] of items.entries()) {
      item.addEventListener("click", (event) => {
        if (!event.target.closest("button, a")) this.#step(list, at);
      });
    }
  }

  /** Shows one step of a list, and rings the last part it names, which is where the step ends. */
  #step(list, at) {
    if (this.#stepping?.list !== list) this.#stopSteps();
    this.#stepping = { list, at };
    const items = [...list.children];
    const { start, bar, back, next, count } = list.lessonSteps;
    list.classList.add("is-stepping");
    for (const [place, item] of items.entries()) {
      item.classList.toggle("is-current", place === at);
      if (place === at) item.setAttribute("aria-current", "step");
      else item.removeAttribute("aria-current");
    }
    start.hidden = true;
    bar.hidden = false;
    count.textContent = `Step ${at + 1} of ${items.length}`;
    back.disabled = at === 0;
    next.textContent = at === items.length - 1 ? "Done" : "Next";
    bringIntoSight(items[at]);
    const part = [...items[at].querySelectorAll(".lesson-part")].at(-1);
    if (part) {
      this.#point(part);
    } else {
      this.#pointer.hide();
      this.#say(count.textContent, items[at]);
    }
  }

  /** Stops stepping through a list, and offers to start again. */
  #stopSteps({ focus = false } = {}) {
    if (!this.#stepping) return;
    const { list } = this.#stepping;
    this.#stepping = null;
    const { start, bar } = list.lessonSteps;
    list.classList.remove("is-stepping");
    for (const item of list.children) {
      item.classList.remove("is-current");
      item.removeAttribute("aria-current");
    }
    bar.hidden = true;
    start.hidden = false;
    this.#pointer?.hide();
    this.#said.textContent = "";
    this.#said.classList.add("z-unseen");
    if (focus) start.focus();
  }
}

/** The longest name a project can have. */
const LONGEST_NAME = 40;

/**
 * Makes a new project named after a lesson, from the blocks the lesson brings. A name that is
 * taken gets a number. Gives back the project's ID and name.
 */
export async function startFrom({ title, starter }) {
  const name = [...title].slice(0, LONGEST_NAME).join("").trim();
  return post("/api/projects", { name, workspace: await get(starter) });
}

/**
 * The lessons in a panel beside the blocks. `popOut(slug)` opens them in a tab of their own, and
 * `draw`, `pointer` and `start` are as in LessonView.
 */
export class LessonsPanel {
  #frame;
  #view;
  #started = false;

  constructor({ popOut, draw, pointer, start }) {
    const body = make("div", { class: "lesson-body" });
    this.#view = new LessonView(body, { moved: (slug) => kept.set(PLACE, slug ?? ""), draw, pointer, start });
    const out = make("button", {
      type: "button",
      class: "z-btn z-plain z-icon",
      id: "lessons-out",
      title: "Open in its own tab",
      onclick: () => popOut(this.#view.slug),
    }, sign(POP_OUT), make("span", { class: "z-unseen" }, "Open in its own tab"));
    this.#frame = new SidePanel({
      name: "lessons",
      title: "Lessons",
      tools: [out],
      body,
      shown: (open) => {
        if (!open) this.#view.leave();
        if (!open || this.#started) return;
        this.#started = true;
        this.#view.show(kept.get(PLACE) || null);
      },
    });
  }

  get frame() {
    return this.#frame;
  }
}

/** The address of the lessons page, at a place or at the Zonk guide's list. */
export const lessonsAddress = (slug) => (slug ? `/lessons#${slug}` : "/lessons");
