// The log: what happened when the project ran, kept on the Pi for looking back later. It opens in
// a window over the blocks, and new lines appear in it while it is open.

import { get, project } from "./api.js";
import { button, dialog, make, when } from "./page.js";

/** A project that writes very fast can't make the page ask more often than this. */
const ASK_EVERY = 250;

/** The open window's way to look again, if one is open. */
let lookAgain = null;

/** Called with each live update: how many lines the open project's log has had. */
export function logHeard(lines) {
  lookAgain?.(lines);
}

/** Opens the log. `find` closes it and brings a block into view. */
export function showLog(id, find) {
  return dialog("Log", (close) => {
    const problem = make("p", { class: "problem", role: "alert" });
    const list = make("ol", { class: "log" });
    let asking = false;
    let again = false;
    let heard = null;
    const fill = (lines) => {
      const following = list.childElementCount === 0
        || list.scrollHeight - list.scrollTop - list.clientHeight < 8;
      list.replaceChildren(...lines.map(({ seconds, text, kind, block, when: at }) =>
        make("li", { class: `is-${kind}` },
          make("time", { title: when(at) }, `${seconds.toFixed(2)} s`),
          make("span", {}, text),
          block ? button("Show the block", () => {
            close();
            find(block);
          }) : null)));
      if (lines.length === 0) list.append(make("li", {}, make("span", {}, "Nothing yet. Press ZONK! to run your project.")));
      if (following) list.scrollTop = list.scrollHeight;
    };
    const ask = async () => {
      if (asking) {
        again = true;
        return;
      }
      asking = true;
      try {
        fill(await get(project(id, "/log")));
        problem.textContent = "";
      } catch (error) {
        problem.textContent = error.message;
      }
      await new Promise((done) => setTimeout(done, ASK_EVERY));
      asking = false;
      if (again && lookAgain) {
        again = false;
        ask();
      }
    };
    lookAgain = (lines) => {
      if (lines === heard) return;
      heard = lines;
      ask();
    };
    ask();
    return [
      make("p", {}, "What happened when your project ran, kept on the Pi. Times count from when it started."),
      problem, list,
      make("div", { class: "row" },
        make("a", { class: "z-btn z-plain", href: `${project(id, "/log")}?file=true`, download: "zonk-log.txt" },
          "Keep a copy"),
        button("Close", () => close())),
    ];
  }, { wide: true }).finally(() => {
    lookAgain = null;
  });
}
