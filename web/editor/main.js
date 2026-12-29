// The editor page. Brings the blocks, saving, running and the live connection together.

import { ask, get, page, post, project } from "./api.js";
import { Live } from "./live.js";
import { ConsolePanel } from "./console.js";
import { DebuggerPanel } from "./debugger.js";
import { kept } from "./kept.js";
import { LessonsPanel, lessonsAddress, startFrom } from "./lessons.js";
import { logHeard, showLog } from "./log.js";
import { button, make } from "./page.js";
import { chooseCheckpoint, chooseProject, chooseStarts } from "./panels.js";
import { LESSON_CHANNEL, Pointer } from "./pointer.js";
import { NEEDS_CHANGE, Saver, forget, leftToSend, unsent } from "./saving.js";
import { Side } from "./side.js";
import { editTune, useNotes } from "./tunes.js";

const at = (id) => document.getElementById(id);
const LAST = "last";
const SAVED_WORDS = {
  saved: "Saved",
  saving: "Saving",
  offline: "Not saved yet. I can't reach the Pi, so I'll keep trying.",
  // The notice over the blocks says why, and what to try.
  failed: "Not saved yet.",
};

let blocks;
let live;
let consolePanel;
let debuggerPanel;
/** The strip on the right of the blocks, and the panels it opens. */
let side;
let saver = null;
/** The open project: its ID, name, and whether this page may change it and why not. */
let open = null;
/** What the Pi last said about the open project. */
let seen = null;
/** A button that does something only once at a time is doing it. */
let busy = false;
/** Ends when that button is done. */
let busyEnds = Promise.resolve();
/** ZONK! was pressed and the Pi hasn't answered yet. */
let starting = false;
/** What the Pi says the open project is doing: `null`, or a key of `DOING`. */
let doing = null;

const DOING = { running: "Running", paused: "Paused", keeping_on: "Keeping things on" };

/** Whether ZONK! is Stop now: the project runs, as the Pi says. */
const canStop = () => !starting && doing !== null;

/**
 * Shows on ZONK! and the tag beside it whether it was pressed and whether the project runs,
 * only as the Pi says. While it runs, ZONK! is Stop. The status line at the bottom says it to
 * screen readers.
 */
/** Rev's stride in a normal run, in seconds: the same as `--stride` in editor.css. */
const STRIDE = 0.36;

/**
 * In slow motion Rev takes one stride for each block, so he never looks faster than the blocks
 * go. He never runs faster than in a normal run.
 */
function runAtPace(seconds) {
  if (seconds && seconds > STRIDE) at("runner").style.setProperty("--stride", `${seconds}s`);
  else at("runner").style.removeProperty("--stride");
}

/** Puts the project's name on its button. A long one is cut short there, so it's whole in the tip. */
function showName(name) {
  at("name").textContent = name;
  at("projects").title = name;
}

function showRunning() {
  const run = at("run");
  // While ZONK! is pressed the page doesn't know the new run yet, so it isn't Stop until then:
  // Stop would stop the run before.
  run.classList.toggle("is-starting", starting);
  run.classList.toggle("is-stop", canStop());
  run.querySelector(".words").textContent = canStop() ? "Stop" : "ZONK!";
  // He stands beside ZONK! while a project is open. The welcome has its own runner.
  at("runner").classList.toggle("is-shown", open !== null);
  at("runner").classList.toggle("is-moving", !starting && doing === "running");
  const state = starting ? "starting" : doing ?? "";
  const tag = at("running");
  tag.dataset.state = state;
}

/** Shows a message over the blocks. One with the same `key` takes the place of an older one. */
function notice(key, words, { actions = [], error = false } = {}) {
  hide(key);
  const card = make("div", { class: `z-card z-msg${error ? " is-error" : ""}`, "data-key": key },
    make("p", {}, words),
    make("div", { class: "row" }, ...actions, button("Close", () => hide(key))));
  at("notices").append(card);
  blocks?.resize();
}

function hide(key) {
  for (const card of at("notices").querySelectorAll(`[data-key="${key}"]`)) card.remove();
  blocks?.resize();
}

/** Hides every notice but the one that asks for a refresh, which stays true whatever is opened. */
function hideAll() {
  for (const card of at("notices").querySelectorAll(':scope > :not([data-key="outdated"])')) card.remove();
}

/** Shows what went wrong, and marks the block it happened on. */
function showFailure(key, error, actions = []) {
  if (error.block) {
    blocks.showProblems([{ block: error.block, message: error.message }]);
    blocks.find(error.block);
  }
  notice(key, error.message, { error: true, actions });
}

/** Shows what went wrong with something a button did. A surprise asks for a refresh. */
function failed(error) {
  if (!error.code) console.error(error);
  showFailure("problem", error.code ? error : new Error("Something went wrong. Refresh this page."));
}

/**
 * Keeps two presses of a button from doing the same thing twice. A press while a project opens
 * is let go too, because it would act on the project before.
 */
const once = (action) => async () => {
  if (busy || openGoing) return;
  busy = true;
  let done;
  busyEnds = new Promise((resolve) => { done = resolve; });
  try {
    await action();
  } catch (error) {
    failed(error);
  } finally {
    busy = false;
    done();
  }
};

// Opening projects

/** Whether a project is being asked for, while the page still shows the one before it. */
let opening = false;
/** What to do about a project that could no longer be saved while another was asked for. */
let lostMeanwhile = null;

/** Asks the Pi for a project, and sends it what a closed page left unsent. */
async function readProject(id, takeOver) {
  const { project: about, editor, workspace } = await post(project(id, "/open"), { page, take_over: takeOver });
  let { revision } = about;
  let saved = workspace;
  let changed = null;
  let refused = null;
  const mine = editor === "you";
  const left = mine && !about.read_only ? unsent(id) : null;
  const send = left && leftToSend(left, revision, workspace);
  if (left && !send) forget(id);
  if (send) {
    try {
      ({ revision } = await ask("PUT", project(id), { page, ...send }));
      saved = send.workspace;
      forget(id);
    } catch (error) {
      if (error.code === "project_changed") {
        forget(id);
        changed = error.message;
      } else if (NEEDS_CHANGE.includes(error.code)) {
        // Sending them again on every open can't help, and would keep the project shut.
        forget(id);
        refused = error.message;
      } else {
        // This page won't show it after all, so it doesn't keep it from another page.
        if (open?.id !== id) post(project(id, "/close"), { page }).catch(() => {});
        throw error;
      }
    }
  }
  return { about, mine, revision, saved, changed, refused };
}

/** The open that is going on, if there is one. It ends before the next one starts. */
let openGoing = null;
/** The project asked for last while it waits for its turn to open, and how. */
let openWanted = null;

/**
 * Opens a project once the open going on and a busy button are done. Of the projects asked for
 * meanwhile, only the last is opened. `again` opens it even if it is open already, because it
 * changed. Gives whether it was opened, and throws if it couldn't be.
 */
async function openLast(id, { takeOver = false, again = false } = {}) {
  const asked = { id, takeOver, again };
  openWanted = asked;
  let waited = false;
  while (openGoing || busy) {
    waited = true;
    await (openGoing?.catch(() => {}) ?? busyEnds);
    if (openWanted !== asked) return false;
  }
  openWanted = null;
  // The open it waited for may have opened it already.
  if (waited && !again && open?.id === id && !(takeOver && open.elsewhere)) return true;
  const going = openProject(id, takeOver).finally(() => {
    if (openGoing === going) openGoing = null;
  });
  openGoing = going;
  await going;
  return true;
}

async function openProject(id, takeOver = false) {
  // A change made a moment ago is kept in the browser before this project is left.
  blocks?.noticeChange();
  // Until the Pi has answered, the page still shows the project before, and goes on saving it.
  // If this one can't be opened, that one is still there with nothing lost.
  opening = true;
  lostMeanwhile = null;
  let read;
  try {
    read = await readProject(id, takeOver);
  } catch (error) {
    opening = false;
    lostMeanwhile?.();
    throw error;
  }
  opening = false;
  const { about, mine, revision, saved, changed, refused } = read;
  saver?.close();
  saver = null;
  if (open && open.id !== id) post(project(open.id, "/close"), { page }).catch(() => {});
  hideAll();
  if (changed) notice("changed", changed);
  const { damaged, missing, long, moved } = await blocks.load(saved);
  const canChange = mine && !about.read_only && !damaged;
  open = { id, name: about.name, revision, canChange, elsewhere: !mine };
  seen = null;
  blocks.setReadOnly(!canChange);
  kept.set(LAST, id);
  history.replaceState(null, "", `#${id}`);
  showName(about.name);
  document.title = `${about.name} - Zonk`;
  for (const part of document.querySelectorAll(".needs-project")) part.disabled = false;
  showRunning();
  at("undo").disabled = at("redo").disabled = !canChange;
  // It is saved in the project, which an older Zonk can't change. Like the name, it is the
  // project's own, so a page that is only looking can't flip it.
  at("start-with-pi").disabled = about.read_only || !mine;
  at("start-with-pi").setAttribute("aria-checked", about.start_with_pi);
  at("saved").textContent = canChange ? "" : "Only looking";
  if (about.read_only) {
    notice("read-only", "This project was made with a newer Zonk. You can look, but not change it.");
  } else if (!mine) {
    explainElsewhere();
  } else if (damaged) {
    notice("damaged",
      "Part of this project is damaged, so I won't change it. Try going back to a checkpoint.",
      { error: true });
  }
  if (missing) {
    notice("missing",
      "This Pi doesn't know some of these blocks, so this project can't run yet. I kept them just as they were.");
  }
  if (long) notice("long", "One stack is very long. Try splitting it, and join the parts with a message.");
  if (moved > 0) {
    notice("moved",
      "Zonk checks types now, and some blocks didn't fit where they were. I moved them out beside their old place, each with a note. Fix them, then press ZONK!");
  }
  if (canChange) {
    saver = new Saver({
      id,
      revision,
      send: async (from, next) =>
        (await ask("PUT", project(id), { page, revision: from, workspace: next })).revision,
      show: (state, error) => {
        at("saved").textContent = SAVED_WORDS[state];
        at("saved").classList.toggle("problem", state === "offline" || state === "failed");
        // What the Pi said stays while the next try is on its way, and goes once it is untrue.
        if (state === "failed") notice("not-saved", error.message, { error: true });
        else if (state !== "saving") hide("not-saved");
      },
      lost: (error) => {
        const act = () => {
          if (error.code === "project_missing") leave("This project was deleted on another page.");
          else reopen(error.message);
        };
        // While another project is asked for, that one takes this one's place if it opens.
        if (opening) lostMeanwhile = act;
        else act();
      },
    });
  }
  // After the Saver, which hides this notice when it starts.
  if (refused) notice("not-saved", `I couldn't save your last changes. ${refused}`, { error: true });
  live.watch(id);
  consolePanel.watch(id, { canAnswer: open.canChange });
  debuggerPanel.watch(id);
  side.restore();
}

function explainElsewhere() {
  notice("elsewhere", "This project is open somewhere else. You can look, or take over.", {
    actions: [button("Take over", () => openLast(open.id, { takeOver: true }).catch(failed), "z-stop")],
  });
}

/** Opens the same project again, because it changed somewhere else. */
async function reopen(words) {
  try {
    if ((await openLast(open.id, { again: true })) && words) notice("changed", words);
  } catch (error) {
    showFailure("problem", error);
  }
}

/** Closes the project and shows the list. */
function leave(words) {
  saver?.close();
  saver = null;
  open = null;
  kept.remove(LAST);
  hideAll();
  if (words) notice("left", words);
  showName("My projects");
  at("saved").textContent = "";
  for (const part of document.querySelectorAll(".needs-project")) part.disabled = true;
  showRunning();
  at("start-with-pi").setAttribute("aria-checked", false);
  live.watch(null);
  consolePanel.watch(null);
  debuggerPanel.watch(null);
  side.close("debugger");
  blocks.load({}).then(() => blocks.setReadOnly(true));
  choose();
}

/** Whether the list of projects is open, so that it opens only once. */
let choosing = false;

async function choose() {
  // Deleting the open project from the list closes it there, and the live view may notice it is
  // gone first. Both ask for the list, and one is enough.
  if (choosing) return;
  choosing = true;
  let chosen;
  try {
    // Once the list is open, the project that is open may be deleted from it.
    await saveAll().catch(() => {});
    chosen = await chooseProject(open?.id ?? null);
  } finally {
    choosing = false;
  }
  if (chosen) await openLast(chosen).catch(failed);
  else if (chosen === "") leave();
  else if (!open) welcome();
}

/** What an empty page shows. */
function welcome() {
  hide("welcome");
  const card = make("div", { class: "z-card welcome", "data-key": "welcome" },
    make("picture", {},
      make("source", { srcset: "/brand/zonk-runner-on-dark.svg", media: "(prefers-color-scheme: dark)" }),
      make("img", { src: "/brand/zonk-runner.svg", alt: "", width: 120 })),
    make("h1", {}, "Yell Zonk and everything runs!"),
    button("Pick a project", choose, "z-stop"));
  at("notices").append(card);
}

// Running

/** Starts the open project. With `step`, it starts paused before its first block, as Step does. */
async function run({ step = false } = {}) {
  starting = true;
  at("state").textContent = "Starting";
  showRunning();
  try {
    await startRun({ step });
  } finally {
    starting = false;
    showRunning();
    if (at("state").textContent === "Starting") at("state").textContent = DOING[doing] ?? "";
  }
}

async function startRun({ step }) {
  hide("problem");
  hide("clash");
  blocks.showProblems([]);
  await saveAll();
  try {
    const { run: started, warning, clash } = await post(project(open.id, "/run"), {
      step,
      breakpoints: blocks.breakpoints,
      slow: debuggerPanel.slow,
    });
    if (warning) showStartWarning(warning, clash);
    // Pressed until the page hears about the new run too, so Stop stops that one.
    await until(() => seen?.project?.live?.run === started);
  } catch (error) {
    if (error.holder === null) throw error;
    showFailure("clash", error, [
      button("Stop that project", once(async () => {
        await post(`/api/runs/${error.holder}/stop`);
        await until(() => !seen?.running.some((other) => other.run === error.holder));
        await run({ step });
      }), "z-stop"),
    ]);
  }
}

/** Sends every change to the Pi, even one made a moment ago. */
/** Opens a project a lesson just made, once the one that is open is saved. */
async function openMade(id) {
  await saveAll();
  await openLast(id);
}

async function saveAll() {
  blocks.noticeChange();
  await saver?.flush();
}

/** Waits for something the Pi will show, but not forever. */
async function until(ready) {
  for (let tries = 0; tries < 50 && !ready(); tries += 1) {
    await new Promise((done) => setTimeout(done, 100));
  }
}

/** Switches whether the open project starts with the Pi, and says what that means. */
async function switchStart() {
  const on = at("start-with-pi").getAttribute("aria-checked") !== "true";
  hide("start");
  const { warning, clash } = await post(project(open.id, "/start-with-pi"), { page, on });
  at("start-with-pi").setAttribute("aria-checked", on);
  if (!on) return;
  if (warning) showStartWarning(warning, clash);
  else notice("start", `${open.name} will start when the Pi turns on. I'll use the version you last ran with ZONK!, so press it again after you change your blocks.`);
}

/** Says what may keep a project from starting with the Pi. A clash can be fixed in the order. */
function showStartWarning(warning, clash) {
  notice("start", warning, { actions: clash ? [button("Start order", openStarts)] : [] });
}

/** Opens the projects that start with the Pi. The open project's switch may change there. */
async function openStarts() {
  hide("start");
  await chooseStarts();
  if (!open) return;
  const found = (await get("/api/projects")).find(({ id }) => id === open.id);
  if (found) at("start-with-pi").setAttribute("aria-checked", found.start_with_pi);
}

const isActive = (now) => ["running", "keeping_on"].includes(now?.phase);

/** The open project as the Pi sees it now, if this message is about it. */
const mine = (now) => (open && now.project?.id === open.id ? now.project : null);

function show(now) {
  const before = seen;
  seen = now;
  hide("offline");
  const current = now.project;
  const others = now.running.filter((other) => other.project !== open?.id).length;
  let state = others === 0 ? "" : `${others} other ${others === 1 ? "project is" : "projects are"} running`;
  if (!open || current?.id !== open.id) {
    if (open && !current && now.asked === open.id) leave("This project was deleted.");
    at("state").textContent = starting ? "Starting" : state;
    doing = null;
    showRunning();
    at("readings").replaceChildren();
    return;
  }
  const running = isActive(current.live);
  document.body.classList.toggle("is-running", running);
  if (running) {
    state = current.live.phase === "keeping_on" ? "Keeping things on" : "Running";
    if (current.live.inside?.paused) state = "Paused";
  } else if (current.live) {
    state = current.live.ended ?? (current.live.phase === "stopped" ? "Stopped." : "Finished.");
  }
  doing = running ? (current.live.inside?.paused ? "paused" : current.live.phase) : null;
  showRunning();
  if (starting) state = "Starting";
  at("state").textContent = state;
  if (!starting && running && (current.ran_revision !== current.revision || saver?.waiting)) {
    at("state").textContent = "The Pi is running an earlier version. Press Stop, then ZONK!, to run your newest blocks.";
  }
  blocks.showBusy(current.live?.blocks ?? []);
  showReadings(current.live?.readings ?? []);
  showProblems(before?.project?.live, current.live);
  if (current.name !== open.name) {
    open.name = current.name;
    showName(current.name);
  }
  if (!busy) at("start-with-pi").setAttribute("aria-checked", current.start_with_pi);
  noticeOthers(current);
}

function showProblems(before, now) {
  if (!now || now.run !== before?.run) hide("live");
  const problems = now?.problems ?? [];
  if (JSON.stringify(problems) === JSON.stringify(before?.run === now?.run ? before?.problems ?? [] : [])) return;
  blocks.showProblems(problems);
  const newest = problems.at(-1);
  if (!newest) return;
  notice("live", newest.message, {
    error: true,
    actions: newest.block ? [button("Show the block", () => blocks.find(newest.block))] : [],
  });
}

/** Notices when another page changed the project, or took it over. */
function noticeOthers({ editor, revision }) {
  if (busy || openGoing || openWanted) return;
  if (open.canChange && editor === "someone_else") {
    reopen();
  } else if (open.canChange && editor === "nobody") {
    // Zonk was restarted, so it forgot who is editing. Opening again waits until this is done.
    once(async () => {
      const { editor: now } = await post(project(open.id, "/open"), { page });
      if (now !== "you") reopen();
    })();
  } else if (!open.canChange && (revision !== open.revision || (open.elsewhere && editor === "nobody"))) {
    reopen();
  }
}

/**
 * Without the Pi, nobody knows what runs, so nothing on the page says what the project is doing.
 * The next live update shows it all again.
 */
function forgetTheRun() {
  doing = null;
  showRunning();
  document.body.classList.remove("is-running");
  at("state").textContent = "";
  blocks.showBusy([]);
  showReadings([]);
  // An answer to an "ask" block couldn't be sent.
  consolePanel?.heard(null);
  debuggerPanel?.lost();
}

/** Shows each sensor's reading as the Pi sends it: a label, a value and a unit for each part. */
function showReadings(readings) {
  at("readings").replaceChildren(...readings.map(({ module, socket, shown }) => {
    // A unit that is a word gets a space before it, and a symbol such as °C or % doesn't.
    const parts = shown.map(({ label, value, unit }) => {
      const gap = /^\p{L}/u.test(unit) ? " " : "";
      return [label, `${value}${gap}${unit}`].filter(Boolean).join(" ");
    });
    const words = parts.join(", ") || "no answer";
    return make("span", { class: "reading" }, `${module} `, make("span", { class: "z-socket" }, socket), ` ${words}`);
  }));
}

// Tunes

async function openTune(field, id) {
  const tune = blocks.tunes.find((found) => found.id === id) ?? null;
  const block = field.getSourceBlock();
  const answer = await editTune(blocks.tunes, tune, {
    block: block.type,
    socket: block.getFieldValue("SOCKET"),
  });
  if (!answer) return;
  if (answer.remove) {
    blocks.changeTunes(blocks.tunes.filter((found) => found !== tune));
  } else if (tune) {
    blocks.changeTunes(blocks.tunes.map((found) => (found === tune ? { ...tune, ...answer } : found)));
  } else {
    const made = { id: globalThis.Blockly.utils.idGenerator.genUid(), ...answer };
    blocks.changeTunes([...blocks.tunes, made], () => {
      if (!block.isDisposed()) field.setValue(made.id);
    });
  }
}

// Starting the page

/** Asks for the class code until it is right. */
function logIn({ name, locked }) {
  const problem = make("p", { class: "problem", role: "alert" });
  const input = make("input", { id: "code", autocomplete: "off", autocapitalize: "none", autofocus: true });
  const form = make("form", {
    async onsubmit(event) {
      event.preventDefault();
      try {
        await post("/api/login", { code: input.value });
        location.reload();
      } catch (error) {
        problem.textContent = error.message;
        input.select();
      }
    },
  }, make("label", { for: "code" }, "Class code"), input, problem,
    make("button", { class: "z-btn z-stop" }, "Go"));
  const explain = make("div", {},
    make("p", {}, "I can't read this Pi's settings, so I'm locked."),
    make("p", {}, "Teachers: turn the Pi off, put its SD card in a computer, and open the file zonk/settings.toml. Look for a mistake in it, then put the card back. The class code should look like this:"),
    make("code", {}, 'class_code = "pick your own"'));
  document.body.replaceChildren(make("main", { class: "welcome z-card" },
    make("img", { src: "/brand/zonk-logo.svg", alt: "Zonk", class: "logo", width: 200 }),
    make("h1", {}, name), locked ? explain : form));
  input.focus();
}

async function start() {
  const hello = await get("/api/hello");
  if (!hello.logged_in) {
    logIn(hello);
    return;
  }
  // Blockly measures words once, so the fonts have to be there first.
  const [list, { Blocks, drawSample }] = await Promise.all([
    get("/api/blocks"),
    import("./workspace.js"),
    document.fonts.load("600 14px Rubik"),
  ]);
  useNotes(list.notes);
  blocks = new Blocks(at("blocks"), list, {
    changed: (workspace) => {
      saver?.changed(workspace);
      // Changed blocks stop a run on the Pi, so they go at once, not a moment later.
      if (starting || doing !== null) saver?.flush().catch(() => {});
    },
    openTune: (field, id) => openTune(field, id),
    refused: (words) => notice("refused", words),
  });
  blocks.setReadOnly(true);
  const keepOpen = at("keep-open");
  keepOpen.hidden = false;
  keepOpen.setAttribute("aria-checked", blocks.keepsOpen);
  keepOpen.addEventListener("click", () => {
    blocks.keepOpen(!blocks.keepsOpen);
    keepOpen.setAttribute("aria-checked", blocks.keepsOpen);
  });
  live = new Live({
    lost: () => {
      forgetTheRun();
      notice("offline", "I can't reach the Pi. I'll keep trying, and your blocks are safe here. Projects on the Pi keep running.");
    },
    outdated: () => {
      notice("outdated", "Zonk on the Pi has changed since this page opened. Refresh the page to keep going.", { actions: [button("Refresh", () => location.reload())] });
    },
  });
  // Each part of the page hears what the Pi sees, in this order.
  live.on("seen", show);
  live.on("seen", (now) => {
    const current = mine(now);
    if (!current) return;
    logHeard(current.log_lines);
    consolePanel.heard(current.live);
  });
  live.on("seen", (now) => debuggerPanel?.heard(mine(now)?.live ?? null));
  at("projects").disabled = false;
  at("projects").addEventListener("click", choose);
  at("undo").addEventListener("click", () => blocks.undo());
  at("redo").addEventListener("click", () => blocks.redo());
  at("run").addEventListener("click", once(() => (canStop() ? post(`/api/runs/${seen.project.live.run}/stop`) : run())));
  at("start-with-pi").addEventListener("click", once(switchStart));
  at("starts").addEventListener("click", () => openStarts().catch((error) => showFailure("problem", error)));
  at("log").addEventListener("click", () => showLog(open.id, (id) => blocks.find(id)));
  consolePanel = new ConsolePanel({
    fail: (error) => showFailure("problem", error.code ? error : new Error("Something went wrong. Refresh this page.")),
  });
  document.querySelector(".middle").append(consolePanel.element);
  debuggerPanel = new DebuggerPanel(blocks, {
    opened: () => side.show("debugger"),
    slowed: runAtPace,
    fail: (error) => showFailure("problem", error.code ? error : new Error("Something went wrong. Refresh this page.")),
    start: once(() => run({ step: true })),
  });
  side = new Side(document.querySelector(".building"));
  side.add(debuggerPanel.frame, { id: "debugger", needsProject: true });
  const pointer = new Pointer();
  // The lessons in a tab of their own ring parts here.
  new BroadcastChannel(LESSON_CHANNEL).addEventListener("message", ({ data }) => {
    if (typeof data?.show === "string") pointer.show(data.show);
    else if (typeof data?.open === "string") openMade(data.open);
    else pointer.hide();
  });
  const lessons = new LessonsPanel({
    draw: drawSample,
    pointer,
    start: async (lesson) => {
      const made = await startFrom(lesson);
      await openMade(made.id);
      return `I made a new project called ${made.name}. It's open now.`;
    },
    popOut: (slug) => {
      window.open(lessonsAddress(slug), "zonk-lessons");
      side.show(null);
    },
  });
  side.add(lessons.frame, { id: "lessons" });
  at("checkpoints").addEventListener("click", once(async () => {
    await saveAll();
    // Opening waits until this button is done, so it isn't waited for here.
    if (await chooseCheckpoint(open.id, open.canChange)) openLast(open.id, { again: true }).catch(failed);
  }));
  new ResizeObserver(() => blocks.resize()).observe(at("blocks"));
  addEventListener("pagehide", () => {
    // A change made a moment ago is kept in the browser, and sent when the project opens again.
    blocks.noticeChange();
    if (open) navigator.sendBeacon(project(open.id, "/close"), JSON.stringify({ page }));
  });
  const last = location.hash.slice(1) || kept.get(LAST);
  if (last) {
    try {
      await openLast(last);
      return;
    } catch (error) {
      if (error.code !== "project_missing") showFailure("problem", error);
      kept.remove(LAST);
    }
  }
  welcome();
}

start().catch((error) => {
  console.error(error);
  document.body.prepend(make("p", { class: "problem", role: "alert" },
    error.code ? error.message : "I couldn't open the editor. Refresh this page."));
});
