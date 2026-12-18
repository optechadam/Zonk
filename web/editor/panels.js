// The lists that open over the blocks: projects, checkpoints and the log.

import { ask, get, page, post, project } from "./api.js";
import { askFor, button, confirmWith, dialog, make, when } from "./page.js";

const WHY = {
  run: "When you pressed ZONK!",
  time: "While you were working",
  asked: "Saved by you",
  before: "Before your blocks were replaced",
  other_page: "From another page",
};

/** Runs something that can fail, and shows why if it does. */
const trying = (problem, action) => async () => {
  problem.textContent = "";
  try {
    await action();
  } catch (error) {
    problem.textContent = error.message;
  }
};

const problemLine = () => make("p", { class: "problem", role: "alert" });

/** The list of projects. Returns the ID of the one to open, or nothing. */
export function chooseProject(current) {
  return dialog("My projects", (close) => {
    const problem = problemLine();
    const list = make("ul", { class: "list" });
    const fill = async () => {
      const [projects, deleted] = await Promise.all([get("/api/projects"), get("/api/trash")]);
      list.replaceChildren(...projects.map(({ id, name, changed, start_with_pi: starts }) =>
        make("li", {},
          make("button", {
            type: "button",
            class: "item",
            "aria-current": id === current ? "true" : null,
            onclick: () => close(id),
          }, make("strong", {}, name), make("small", {}, id === current ? "Open now" : `Changed ${when(changed)}`),
            starts ? make("small", {}, "Runs when the Pi turns on") : null),
          button("Rename", trying(problem, async () => {
            const words = await askFor(`Rename ${name}`, { value: name, done: "Rename it" });
            if (!words) return;
            await post(project(id, "/name"), { page, name: words });
            await fill();
          })),
          button("Delete", trying(problem, async () => {
            const sure = await confirmWith(`Delete ${name}?`,
              "It stops if it's running. You can get it back from Deleted projects.", "Delete it");
            if (!sure) return;
            await ask("DELETE", project(id), { page });
            if (id === current) close("");
            else await fill();
          })))));
      if (projects.length === 0) list.append(make("li", {}, "No projects yet."));
      trash.hidden = deleted.length === 0;
      gone.replaceChildren(...deleted.map(({ id, name }) =>
        make("li", {}, make("span", { class: "item" }, name),
          button("Get it back", trying(problem, async () => {
            await post(`/api/trash/${id}/restore`);
            await fill();
          })))));
    };
    const gone = make("ul", { class: "list" });
    const trash = make("details", { hidden: true }, make("summary", {}, "Deleted projects"), gone);
    trying(problem, fill)();
    return [
      make("div", { class: "row" },
        button("New project", trying(problem, async () => {
          const name = await askFor("Name your project", { value: "My project", done: "Make it" });
          if (name) close((await post("/api/projects", { name })).id);
        }), "z-stop"),
        current ? button("Back to my blocks", () => close()) : null),
      problem, list, trash,
    ];
  });
}

/**
 * The projects that start when the Pi turns on, from the top down. They can be moved, turned off
 * and added.
 */
export function chooseStarts() {
  return dialog("Start with the Pi", (close) => {
    const problem = problemLine();
    const list = make("ul", { class: "list starts" });
    const others = make("ul", { class: "list" });
    const othersPart = make("div", {}, make("h3", {}, "Other projects"), others);
    let order = [];
    const switchStart = (id, on) => post(project(id, "/start-with-pi"), { on });
    const move = async (from, to) => {
      const ids = [...order];
      [ids[from], ids[to]] = [ids[to], ids[from]];
      try {
        await post("/api/starts", { ids });
      } finally {
        await fill();
      }
    };
    const fill = async () => {
      const [starts, projects] = await Promise.all([get("/api/starts"), get("/api/projects")]);
      order = starts.map(({ id }) => id);
      list.replaceChildren(...starts.map(({ id, name, problem: why }, at) => {
        const up = button("Move up", trying(problem, () => move(at, at - 1)));
        const down = button("Move down", trying(problem, () => move(at, at + 1)));
        up.disabled = at === 0;
        down.disabled = at === starts.length - 1;
        return make("li", {},
          make("span", { class: "item" },
            make("strong", {}, `${at + 1}. ${name}`),
            why
              ? make("small", { class: "is-problem" }, `Won't start. ${why}`)
              : make("small", {}, "Starts with the version last run with ZONK!")),
          up, down,
          button("Don't start", trying(problem, async () => {
            await switchStart(id, false);
            await fill();
          })));
      }));
      if (starts.length === 0) list.append(make("li", {}, "No projects start with the Pi yet."));
      const rest = projects.filter((found) => !found.start_with_pi);
      othersPart.hidden = rest.length === 0;
      others.replaceChildren(...rest.map(({ id, name }) =>
        make("li", {}, make("span", { class: "item" }, name),
          button("Start it too", trying(problem, async () => {
            await switchStart(id, true);
            await fill();
          })))));
    };
    trying(problem, fill)();
    return [
      make("p", {}, "These projects start by themselves when the Pi turns on, from the top down. If two use the same socket, the higher one gets it."),
      problem, list, othersPart,
      make("div", { class: "row" }, button("Close", () => close(), "z-stop")),
    ];
  });
}

/** The list of checkpoints. Returns true if the blocks were replaced. */
export function chooseCheckpoint(id, canChange) {
  return dialog("Checkpoints", (close) => {
    const problem = problemLine();
    const list = make("ul", { class: "list" });
    const fill = async () => {
      const found = await get(project(id, "/checkpoints"));
      list.replaceChildren(...found.map(({ number, kind, name, made }) =>
        make("li", {},
          make("span", { class: "item" },
            make("strong", {}, name ?? WHY[kind] ?? "Checkpoint"), make("small", {}, when(made))),
          canChange ? button("Go back to this", trying(problem, async () => {
            await post(project(id, `/checkpoints/${number}/go-back`), { page });
            close(true);
          })) : null)));
      if (found.length === 0) list.append(make("li", {}, "None yet. Pressing ZONK! makes one."));
    };
    trying(problem, fill)();
    return [
      make("p", {}, "Earlier copies of your project. Your newest blocks are kept too, so you can always come back."),
      make("div", { class: "row" },
        canChange ? button("Save a checkpoint", trying(problem, async () => {
          const name = await askFor("Name this checkpoint", { value: "works great", done: "Save it" });
          if (!name) return;
          await post(project(id, "/checkpoints"), { name });
          await fill();
        }), "z-stop") : null,
        button("Close", () => close())),
      problem, list,
    ];
  }).then(Boolean);
}

/** What happened when a project ran. `find` shows a block and closes the log. */
export function showLog(id, find) {
  return dialog("Log", (close) => {
    const problem = problemLine();
    const list = make("ol", { class: "log" });
    const fill = async () => {
      const lines = await get(project(id, "/log"));
      list.replaceChildren(...lines.map(({ seconds, text, kind, block, when: at }) =>
        make("li", { class: `is-${kind}` },
          make("time", { title: when(at) }, `${seconds.toFixed(2)} s`),
          make("span", {}, text),
          block && find ? button("Show the block", () => {
            close();
            find(block);
          }) : null)));
      if (lines.length === 0) list.append(make("li", {}, "Nothing yet. Press ZONK! to run your project."));
      list.lastElementChild.scrollIntoView({ block: "nearest" });
    };
    trying(problem, fill)();
    return [
      make("p", {}, "What your project did. Times count from when it started."),
      problem, list,
      make("div", { class: "row" },
        button("Refresh", trying(problem, fill)),
        make("a", { class: "z-btn z-plain", href: `${project(id, "/log")}?file=true`, download: "zonk-log.txt" },
          "Keep a copy"),
        button("Close", () => close(), "z-stop")),
    ];
  }, { wide: true });
}
