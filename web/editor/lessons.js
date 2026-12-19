// The user guide as lessons: in a panel beside the blocks, and on a page of its own. Each lesson
// is one section of the guide, which the Pi turns into HTML when Zonk is built. That HTML is
// Zonk's own, never a kid's, so it can go in as HTML.

import { get } from "./api.js";
import { button, make } from "./page.js";
import { SidePanel, sign } from "./side.js";

/** The lesson open in the panel, kept in this browser. */
const PLACE = "zonk-lesson";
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

/** Shows the list of lessons in `place`, or one lesson. `moved(slug)` hears which one is shown. */
export class LessonView {
  #place;
  #moved;
  #slug = null;

  constructor(place, { moved = () => {} } = {}) {
    this.#place = place;
    this.#moved = moved;
  }

  /** The lesson shown, or null for the list. */
  get slug() {
    return this.#slug;
  }

  /** Shows a lesson by its name, or the list for null or a name that isn't there. */
  async show(slug) {
    let guide;
    try {
      guide = await load();
    } catch (error) {
      this.#place.replaceChildren(
        make("p", { class: "problem", role: "alert" }, `I can't get the lessons. ${error.message}`),
        button("Try again", () => this.show(slug)));
      return;
    }
    const at = guide.lessons.findIndex((lesson) => lesson.slug === slug);
    this.#slug = at < 0 ? null : slug;
    if (at < 0) this.#drawList(guide);
    else this.#drawLesson(guide, at);
    this.#place.scrollTop = 0;
    this.#moved(this.#slug);
  }

  #drawList(guide) {
    const list = make("ol", { class: "lesson-list" }, ...guide.lessons.map((lesson) =>
      make("li", {}, button(lesson.title, () => this.show(lesson.slug), "z-plain lesson-pick"))));
    this.#place.replaceChildren(this.#text(guide.intro), list, this.#text(guide.footer, "lesson-footer"));
  }

  #drawLesson(guide, at) {
    const lesson = guide.lessons[at];
    const before = guide.lessons[at - 1];
    const after = guide.lessons[at + 1];
    const title = make("h2", { class: "lesson-title", tabindex: "-1" }, lesson.title);
    const go = (other, words) => other ? button(`${words}: ${other.title}`, () => this.show(other.slug)) : null;
    this.#place.replaceChildren(
      make("div", { class: "lesson-top" }, button("All lessons", () => this.show(null)),
        make("span", { class: "lesson-count" }, `Lesson ${at + 1} of ${guide.lessons.length}`)),
      make("article", { class: "lesson" }, title, this.#text(lesson.html)),
      make("nav", { class: "lesson-turn", "aria-label": "Other lessons" }, go(before, "Back"), go(after, "Next")));
    title.focus({ preventScroll: true });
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
    return text;
  }
}

/** The lessons in a panel beside the blocks. `popOut(slug)` opens them in a tab of their own. */
export class LessonsPanel {
  #frame;
  #view;
  #started = false;

  constructor({ popOut }) {
    const body = make("div", { class: "lesson-body" });
    this.#view = new LessonView(body, { moved: (slug) => localStorage.setItem(PLACE, slug ?? "") });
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
        if (!open || this.#started) return;
        this.#started = true;
        this.#view.show(localStorage.getItem(PLACE) || null);
      },
    });
  }

  get frame() {
    return this.#frame;
  }
}

/** The address of the lessons page, at a lesson or at the list. */
export const lessonsAddress = (slug) => (slug ? `/lessons#${slug}` : "/lessons");
