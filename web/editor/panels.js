// The lists that open over the blocks: projects and checkpoints.

import { ask, get, page, post, project } from "./api.js";
import { LONGEST_NAME, askFor, button, confirmWith, dialog, make, when } from "./page.js";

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

/** The project a row is for. */
const idOf = (row) => row.dataset.id ?? row.querySelector("[data-id]")?.dataset.id;

/** The rows of a list that have something to press, so not "No projects yet." */
const rowsOf = (list) => [...list.children].filter((row) => controls(row).length > 0);

const controls = (row) => [...row.querySelectorAll("button, a[href]")];

/**
 * Notes where the keyboard focus is in these lists before they are drawn again, and gives what
 * puts it back after: on the same button of the same project's row, or else on the row that took
 * its place, the last row, or `fallback` when the list is empty. Without it the focus would go
 * with the old buttons, and someone using the keyboard would start again from the top.
 */
function keepFocus(lists, fallback) {
  const focused = document.activeElement;
  for (const list of lists) {
    const rows = rowsOf(list);
    const row = rows.find((found) => found.contains(focused));
    if (!row) continue;
    const id = idOf(row);
    const place = rows.indexOf(row);
    const button = controls(row).indexOf(focused);
    return () => {
      const now = rowsOf(list);
      const same = (id && now.find((found) => idOf(found) === id)) || now[Math.min(place, now.length - 1)];
      if (!same) {
        fallback()?.focus();
        return;
      }
      const choices = controls(same);
      const wanted = choices[button];
      // A button that is put away, such as a project's when another is chosen, can't have it.
      (wanted && !wanted.closest("[hidden]") ? wanted : choices[0]).focus();
    };
  }
  return () => {};
}

/**
 * Moves the keyboard focus to `fallback` if it is in `leaving`, which is about to be disabled or
 * hidden. The focus would otherwise fall to the page behind the dialog.
 */
function moveFocusFrom(leaving, fallback) {
  if (leaving.contains(document.activeElement)) fallback.focus();
}

/** The list of projects. Returns the ID of the one to open, or nothing. */
export function chooseProject(current) {
  return dialog("My projects", (close) => {
    const problem = problemLine();
    // Each project's name has a line of its own. What can be done to it shows underneath once it
    // is chosen, so the list stays short.
    const list = make("ul", { class: "list is-stacked" });
    /** The project whose buttons show: the open one at first. */
    let chosen = current;
    const choose = (id) => {
      chosen = id;
      for (const row of list.children) {
        const mine = row.dataset.id === id;
        row.querySelector(".item")?.setAttribute("aria-expanded", String(mine));
        const actions = row.querySelector(".actions");
        if (actions) actions.hidden = !mine;
      }
    };
    const fill = async () => {
      const [projects, deleted] = await Promise.all([get("/api/projects"), get("/api/trash")]);
      const putBack = keepFocus([list, gone], () => newProject);
      list.replaceChildren(...projects.map(({ id, name, changed, start_with_pi: starts }) =>
        make("li", { "data-id": id },
          make("button", {
            type: "button",
            class: "item",
            "aria-current": id === current ? "true" : null,
            "aria-expanded": "false",
            // Choosing it again puts its buttons away.
            onclick: () => choose(chosen === id ? null : id),
            ondblclick: () => close(id),
          }, make("strong", {}, name), make("small", {}, id === current ? "Open now" : `Changed ${when(changed)}`),
            starts ? make("small", {}, "Runs when the Pi turns on") : null),
          make("div", { class: "actions", hidden: true },
            button("Open", () => close(id), "z-stop"),
            button("Rename", trying(problem, async () => {
              const words = await askFor(`Rename ${name}`, { value: name, done: "Rename it" });
              if (!words) return;
              await post(project(id, "/name"), { page, name: words });
              await fill();
            })),
            button("Duplicate", trying(problem, async () => {
              // A long name is cut to leave room for " copy".
              const end = " copy";
              const start = Array.from(name).slice(0, LONGEST_NAME - end.length).join("").trimEnd();
              const words = await askFor(`Duplicate ${name}`, { value: `${start}${end}`, done: "Make a copy" });
              if (!words) return;
              await post(project(id, "/duplicate"), { name: words });
              await fill();
            })),
            // The browser keeps the file under the project's name, with the letters it allows.
            make("a", { class: "z-btn z-plain", href: project(id, "/file"), download: `${name}.json` }, "Save to a file"),
            button("Delete", trying(problem, async () => {
              const sure = await confirmWith(`Delete ${name}?`,
                "It stops if it's running. You can get it back from Deleted projects.", "Delete it");
              if (!sure) return;
              await ask("DELETE", project(id), { page });
              if (id === current) close("");
              else await fill();
            }))))));
      choose(chosen);
      if (projects.length === 0) list.append(make("li", {}, "No projects yet."));
      if (deleted.length === 0) moveFocusFrom(trash, newProject);
      trash.hidden = deleted.length === 0;
      gone.replaceChildren(...deleted.map(({ id, name }) =>
        make("li", {}, make("span", { class: "item" }, name),
          button("Get it back", trying(problem, async () => {
            await post(`/api/trash/${id}/restore`);
            await fill();
          })),
          button("Delete for good", trying(problem, async () => {
            const sure = await confirmWith(`Delete ${name} for good?`,
              "It will be gone from this Pi. You can't undo this.", "Delete for good", { careful: true });
            if (!sure) return;
            await ask("DELETE", `/api/trash/${id}`);
            await fill();
          })))));
      putBack();
    };
    const gone = make("ul", { class: "list" });
    const empty = button("Empty deleted projects", trying(problem, async () => {
      const sure = await confirmWith("Empty deleted projects?",
        "Every deleted project will be gone from this Pi. You can't undo this.", "Empty them", { careful: true });
      if (!sure) return;
      await ask("DELETE", "/api/trash");
      await fill();
    }));
    const trash = make("details", { hidden: true }, make("summary", {}, "Deleted projects"), gone, empty);
    const newProject = button("New project", trying(problem, async () => {
      const name = await askFor("Name your project", { value: "My project", done: "Make it" });
      if (name) close((await post("/api/projects", { name })).id);
    }), "z-stop");
    trying(problem, fill)();
    return [
      make("div", { class: "row" },
        newProject,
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
    /** The project the arrows move. */
    let chosen = null;
    const switchStart = (id, on) => post(project(id, "/start-with-pi"), { page, on });
    const move = async (from, to) => {
      if (to === from || to < 0 || to >= order.length) return;
      const ids = [...order];
      ids.splice(to, 0, ...ids.splice(from, 1));
      try {
        await post("/api/starts", { ids });
      } finally {
        await fill();
      }
    };
    const handle = (name, at) => make("button", {
      type: "button",
      class: "z-btn z-plain handle",
      "aria-label": `Move ${name}: drag it, or use the up and down arrow keys`,
      title: "Drag to move",
      onpointerdown: (event) => drag(event, at),
      onkeydown: (event) => {
        const step = { ArrowUp: -1, ArrowDown: 1 }[event.key];
        if (!step) return;
        event.preventDefault();
        choose(order[at]);
        trying(problem, () => move(at, at + step))();
      },
    }, grip());
    /** Follows the pointer with one row, makes room for it, and moves it where it's let go. */
    const drag = (event, from) => {
      if (event.button !== 0) return;
      event.preventDefault();
      const rows = [...list.children];
      const boxes = rows.map((row) => row.getBoundingClientRect());
      const row = rows[from];
      choose(order[from]);
      const room = (boxes[1]?.top ?? boxes[0].bottom) - boxes[0].top;
      const startY = event.clientY;
      const grabbed = event.currentTarget;
      let to = from;
      grabbed.setPointerCapture(event.pointerId);
      row.classList.add("is-dragged");
      const follow = (moved) => {
        const by = moved.clientY - startY;
        const middle = (boxes[from].top + boxes[from].bottom) / 2 + by;
        to = boxes.filter((box, at) => at !== from && (box.top + box.bottom) / 2 < middle).length;
        row.style.transform = `translateY(${by}px)`;
        rows.forEach((other, at) => {
          if (at === from) return;
          const shift = (at > from && at <= to) ? -room : (at < from && at >= to) ? room : 0;
          other.style.transform = shift ? `translateY(${shift}px)` : "";
        });
      };
      const end = (done) => {
        grabbed.removeEventListener("pointermove", follow);
        grabbed.removeEventListener("pointerup", end);
        grabbed.removeEventListener("pointercancel", end);
        for (const other of rows) other.style.transform = "";
        row.classList.remove("is-dragged");
        if (done.type === "pointerup") trying(problem, () => move(from, to))();
      };
      grabbed.addEventListener("pointermove", follow);
      grabbed.addEventListener("pointerup", end);
      grabbed.addEventListener("pointercancel", end);
    };
    const fill = async () => {
      const [starts, projects] = await Promise.all([get("/api/starts"), get("/api/projects")]);
      const putBack = keepFocus([list, others], () => closer);
      order = starts.map(({ id }) => id);
      if (!order.includes(chosen)) chosen = order[0] ?? null;
      list.replaceChildren(...starts.map(({ id, name, problem: why }, at) =>
        make("li", {},
          handle(name, at),
          make("button", {
            type: "button",
            class: "item",
            "data-id": id,
            "aria-pressed": String(id === chosen),
            onclick: () => choose(id),
          },
          make("strong", {}, `${at + 1}. ${name}`),
          why
            ? make("small", { class: "is-problem" }, `Won't start. ${why}`)
            : make("small", {}, "Starts with the version last run with ZONK!")))));
      choose(chosen);
      if (starts.length === 0) list.append(make("li", {}, "No projects start with the Pi yet."));
      const rest = projects.filter((found) => !found.start_with_pi);
      othersPart.hidden = rest.length === 0;
      others.replaceChildren(...rest.map(({ id, name }) =>
        make("li", {}, make("span", { class: "item" }, name),
          button("Start it too", trying(problem, async () => {
            await switchStart(id, true);
            await fill();
          })))));
      putBack();
    };
    const at = () => order.indexOf(chosen);
    const up = arrow("Move up", "M9 3l6 7h-4v5H7v-5H3z", trying(problem, () => move(at(), at() - 1)));
    const down = arrow("Move down", "M9 15l6-7h-4V3H7v5H3z", trying(problem, () => move(at(), at() + 1)));
    const off = button("Don't start", trying(problem, async () => {
      await switchStart(chosen, false);
      await fill();
    }));
    /** Marks the project the arrows move, and which arrows can move it. */
    const choose = (id) => {
      chosen = id;
      for (const item of list.querySelectorAll(".item[data-id]")) {
        item.setAttribute("aria-pressed", String(item.dataset.id === id));
      }
      const can = new Map([[up, at() > 0], [down, at() >= 0 && at() < order.length - 1], [off, at() >= 0]]);
      // A button that can't be pressed now hands the focus to the first one that can, or Close.
      const next = [...can].find(([, on]) => on)?.[0] ?? closer;
      for (const [tool, on] of can) {
        if (!on) moveFocusFrom(tool, next);
      }
      for (const [tool, on] of can) tool.disabled = !on;
    };
    const closer = button("Close", () => close(), "z-stop");
    trying(problem, fill)();
    return [
      make("p", {}, "These projects start by themselves when the Pi turns on, from the top down. If two use the same socket, the higher one gets it. Pick one and move it with the arrows, or drag it by its handle."),
      make("div", { class: "row starts-tools" }, up, down, off),
      problem, list, othersPart,
      make("div", { class: "row" }, closer),
    ];
  });
}

/** A button with only an arrow on it. `label` says what it does. */
function arrow(label, path, onclick) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 18 18");
  svg.setAttribute("aria-hidden", "true");
  const shape = document.createElementNS("http://www.w3.org/2000/svg", "path");
  shape.setAttribute("d", path);
  svg.append(shape);
  return make("button", { type: "button", class: "z-btn z-plain arrow", "aria-label": label, title: label, onclick }, svg);
}

/** Six dots, the usual sign that something can be dragged. */
function grip() {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 18 18");
  svg.setAttribute("aria-hidden", "true");
  for (const [x, y] of [[6, 3], [12, 3], [6, 9], [12, 9], [6, 15], [12, 15]]) {
    const dot = document.createElementNS("http://www.w3.org/2000/svg", "circle");
    dot.setAttribute("cx", x);
    dot.setAttribute("cy", y);
    dot.setAttribute("r", 1.8);
    svg.append(dot);
  }
  return svg;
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

