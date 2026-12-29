// The lessons on a page of their own, opened from the panel beside the blocks. The address says
// which lesson is open, so the browser's Back button goes to the one before. Samples are drawn
// with this Pi's blocks, as in the editor.

import { get } from "./api.js";
import { button, make } from "./page.js";
import { LessonView, startFrom } from "./lessons.js";
import { LESSON_CHANNEL } from "./pointer.js";

const place = document.querySelector("#lessons");
const slugHere = () => decodeURIComponent(location.hash.slice(1)) || null;

const moved = (slug) => {
  const title = slug ? place.querySelector(".lesson-title")?.textContent : null;
  document.title = title ? `${title} - Zonk lessons` : "Lessons - Zonk";
  if (slug !== slugHere()) history.pushState(null, "", slug ? `#${slug}` : location.pathname);
};

/** Blocks for drawing samples. Without them the samples stay text, and the lessons still work. */
async function blocksForSamples() {
  try {
    // Blockly measures words once, so the fonts have to be there first.
    const [list, { defineAlone, drawSample }] = await Promise.all([
      get("/api/blocks"),
      import("./workspace.js"),
      document.fonts.load("600 14px Rubik"),
    ]);
    defineAlone(list);
    return drawSample;
  } catch (error) {
    console.error(error);
    return null;
  }
}

/** Rings parts in the editor's tab, which is beside this one. Whether it is open can't be known. */
const channel = new BroadcastChannel(LESSON_CHANNEL);
const pointer = {
  show(words) {
    channel.postMessage({ show: words });
    return true;
  },
  hide() {
    channel.postMessage({ hide: true });
  },
};

/** Opens the lessons, or says that it can't, with a button to try again. */
async function open() {
  let hello;
  try {
    hello = await get("/api/hello");
  } catch (error) {
    console.error(error);
    place.replaceChildren(
      make("p", { class: "problem", role: "alert" }, `I can't get the lessons. ${error.message}`),
      button("Try again", open));
    return;
  }
  if (hello.logged_in) {
    // The editor's tab, if it is open, opens the new project.
    const start = async (lesson) => {
      const made = await startFrom(lesson);
      channel.postMessage({ open: made.id });
      return `I made a new project called ${made.name}. Look for it in Zonk's tab, or in My projects.`;
    };
    const view = new LessonView(place, { moved, draw: await blocksForSamples(), pointer, start });
    addEventListener("popstate", () => view.show(slugHere()));
    await view.show(slugHere());
  } else {
    place.replaceChildren(make("p", {}, "Open Zonk and type the class code first. Then the lessons open here."),
      make("a", { class: "z-btn z-stop", href: "/" }, "Open Zonk"));
  }
}

await open();
