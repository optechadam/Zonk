// The block area: Blockly, set up for Zonk.

import { zonkBlockTextCss, zonkDark, zonkLight, injectZonkBlockText } from "/brand/blockly-theme.js";
import { defineBlocks, definePlaceholder, shapeOf, useTunes } from "./fields.js";
import { findMissing, longestStack, summarize } from "./opening.js";
import { askFor, confirmWith, dialog, button, make } from "./page.js";
import { explainRefusals, makeVariable, variablesDrawer, whileOpening } from "./types.js";
import { upgrade } from "./upgrade.js";

const Blockly = globalThis.Blockly;
const CLIPBOARD = "zonk:clipboard";
const SIZE = "zonk:size";
const KEEP_OPEN = "zonk:keep-open";
const [SMALLEST, LARGEST] = [0.5, 2.5];
/** Fields are 36 pixels high. With a finger they have to be bigger to hit. */
const START_SCALE = matchMedia("(pointer: coarse)").matches ? 1.25 : 1;
const SUGGEST_SPLIT_AT = 200;
const dark = matchMedia("(prefers-color-scheme: dark)");

/** Blockly writes its menus In Title Case. Zonk uses sentence case everywhere. */
const IN_SENTENCE_CASE = [
  "ADD_COMMENT", "ARIA_LABEL_COMMENT_COLLAPSE", "ARIA_LABEL_COMMENT_EXPAND", "CLEAN_UP",
  "DELETE_BLOCK", "DELETE_X_BLOCKS", "DISABLE_BLOCK", "DUPLICATE_COMMENT", "EDIT_BLOCK_CONTENTS",
  "ENABLE_BLOCK", "ICON_LABEL_COMMENT_CLOSED", "ICON_LABEL_COMMENT_OPEN",
  "ICON_LABEL_WARNING_CLOSED", "ICON_LABEL_WARNING_OPEN", "MOVE_BLOCK", "REMOVE_COMMENT",
];
for (const name of IN_SENTENCE_CASE) {
  const words = Blockly.Msg[name];
  Blockly.Msg[name] = words.charAt(0) + words.slice(1).toLowerCase();
}

const tunes = new WeakMap();
const tunesIn = (workspace) => tunes.get(workspace?.targetWorkspace ?? workspace) ?? [];

/** Saves a project's tunes along with its blocks. They load first, because blocks name them. */
Blockly.serialization.registry.register("zonk_tunes", {
  priority: Blockly.serialization.priorities.BLOCKS + 1,
  save: (workspace) => (tunesIn(workspace).length > 0 ? tunesIn(workspace) : null),
  load: (saved, workspace) => tunes.set(workspace, saved),
  clear: (workspace) => tunes.delete(workspace),
});

/** A change to the list of tunes, so it can be undone like any other edit. */
class TunesChanged extends Blockly.Events.Abstract {
  constructor(workspace, before, after) {
    super();
    this.type = "zonk_tunes_changed";
    this.isBlank = false;
    this.workspaceId = workspace.id;
    this.recordUndo = Blockly.Events.getRecordUndo();
    this.group = Blockly.Events.getGroup();
    this.before = before;
    this.after = after;
  }

  isNull() {
    return false;
  }

  run(forward) {
    const workspace = Blockly.Workspace.getById(this.workspaceId);
    showTunes(workspace, forward ? this.after : this.before);
  }
}

function showTunes(workspace, list) {
  tunes.set(workspace, list);
  for (const block of workspace.getAllBlocks(false)) {
    block.getField("TUNE")?.refresh?.();
  }
}

/**
 * Makes long stacks quick to open. For every word it measures, Blockly asks the browser for its
 * font, which makes the browser work out the styles of the whole unfinished stack again. While
 * this runs, the answer for each kind of word is remembered.
 */
function withQuickFonts(work) {
  const real = window.getComputedStyle;
  const known = new Map();
  window.getComputedStyle = (element, part) => {
    if (part || !(element instanceof SVGTextElement)) return real.call(window, element, part);
    const kind = element.getAttribute("class") ?? "";
    if (!known.has(kind)) {
      const { fontSize, fontWeight, fontFamily, letterSpacing, wordSpacing } = real.call(window, element);
      known.set(kind, { fontSize, fontWeight, fontFamily, letterSpacing, wordSpacing });
    }
    return known.get(kind);
  };
  return work().finally(() => {
    window.getComputedStyle = real;
  });
}

/** The area where kids build. */
export class Blocks {
  #workspace;
  #element;
  #definitions;
  #changed;
  #last = "";
  #loading = false;
  #busy = new Set();
  #problems = new Map();

  /**
   * `changed(workspace)` is called after each real change. `openTune` opens the tune grid, and
   * `refused(words)` says why a block didn't fit where it was dropped.
   */
  constructor(element, { blocks, toolbox }, { changed, openTune, refused }) {
    this.#element = element;
    this.#definitions = blocks;
    this.#changed = changed;
    defineBlocks(blocks);
    // The Variables drawer shows the variables there are, so it is made each time it opens.
    const variables = toolbox.contents.find((drawer) => drawer.categorystyle === "variables_category");
    const drawVariables = variablesDrawer(variables?.contents ?? []);
    if (variables) {
      variables.custom = "ZONK_VARIABLES";
      delete variables.contents;
    }
    useTunes(tunesIn, openTune);
    useOwnDialogs();
    injectZonkBlockText();
    // The brand's rule for dark words on bright blocks, for the drawers too.
    document.head.append(make("style", {}, zonkBlockTextCss.replaceAll(".blocklySvg", ".blocklyFlyout")));
    Blockly.FlyoutButton.TEXT_MARGIN_Y = 8;
    Blockly.FlyoutButton.TEXT_MARGIN_X = 14;
    this.#workspace = Blockly.inject(element, {
      toolbox,
      theme: dark.matches ? zonkDark : zonkLight,
      renderer: "zonk",
      plugins: { connectionChecker: "zonk" },
      media: "/blockly/media/",
      trashcan: true,
      collapse: false,
      comments: true,
      move: { scrollbars: true, drag: true, wheel: true },
      zoom: { controls: true, pinch: true, startScale: START_SCALE, maxScale: LARGEST, minScale: SMALLEST },
    });
    this.#setUpDrawer();
    this.#rememberSize();
    for (const [place, item] of this.#workspace.getToolbox().getToolboxItems().entries()) {
      const blocksStyle = toolbox.contents[place].categorystyle.replace("_category", "_blocks");
      item.getDiv().classList.toggle("is-bright", zonkBlockTextCss.includes(`.${blocksStyle} `));
    }
    dark.addEventListener("change", () => {
      this.#workspace.setTheme(dark.matches ? zonkDark : zonkLight);
    });
    this.#workspace.registerToolboxCategoryCallback("ZONK_VARIABLES", drawVariables);
    this.#workspace.registerButtonCallback("zonk_new_variable", async () => {
      if (!(await makeVariable(this.#workspace))) return;
      // The drawer shows the new variable at once, in its type's shape.
      const toolbox = this.#workspace.getToolbox();
      const drawer = toolbox.getToolboxItems().find((item) => item.getName?.() === "Variables");
      if (toolbox.getSelectedItem() === drawer) toolbox.refreshSelection();
      else toolbox.setSelectedItem(drawer);
    });
    explainRefusals(this.#workspace, (words) => refused?.(words));
    let asked = false;
    this.#workspace.addChangeListener((event) => {
      if (event.isUiEvent || asked || this.#loading) return;
      asked = true;
      // Several events belong to one change, such as a drag that also deletes.
      setTimeout(() => {
        asked = false;
        this.noticeChange();
      });
    });
    this.#useOwnClipboard();
  }

  /** Keeps the drawer's blocks at one size, and lets it stay open. */
  #setUpDrawer() {
    const toolbox = this.#workspace.getToolbox();
    const drawer = toolbox.getFlyout();
    drawer.getFlyoutScale = () => START_SCALE;
    // A drawer that stays open has its own room, which would be left empty without one.
    const close = toolbox.clearSelection;
    toolbox.clearSelection = () => {
      if (!this.keepsOpen) close.call(toolbox);
    };
    this.keepOpen(localStorage.getItem(KEEP_OPEN) === "yes");
  }

  get keepsOpen() {
    return !this.#workspace.getToolbox().getFlyout().autoClose;
  }

  /** Whether the drawer stays open after a block is dragged out. */
  keepOpen(on) {
    localStorage.setItem(KEEP_OPEN, on ? "yes" : "no");
    const toolbox = this.#workspace.getToolbox();
    toolbox.getFlyout().setAutoClose(!on);
    if (!on) toolbox.clearSelection();
    else if (!toolbox.getSelectedItem()) {
      toolbox.setSelectedItem(toolbox.getPreviouslySelectedItem() ?? toolbox.getToolboxItems()[0]);
    }
    this.resize();
  }

  /** Opens with the size that was last chosen in this browser. */
  #rememberSize() {
    const size = Number(localStorage.getItem(SIZE));
    if (size >= SMALLEST && size <= LARGEST) this.#workspace.setScale(size);
    this.#workspace.addChangeListener((event) => {
      if (event.type === Blockly.Events.VIEWPORT_CHANGE && event.scale !== event.oldScale) {
        localStorage.setItem(SIZE, event.scale);
      }
    });
  }

  /** Reports a change at once. Blockly only reports it a moment later. */
  noticeChange() {
    if (this.#loading || this.#workspace.isReadOnly()) return;
    const saved = this.save();
    const text = JSON.stringify(saved);
    if (text === this.#last) return;
    this.#last = text;
    this.#changed(saved);
  }

  save() {
    return Blockly.serialization.workspaces.save(this.#workspace);
  }

  /**
   * Opens a project's blocks. Returns what to tell the kid: whether blocks are `missing` from
   * this Pi, whether it opened `damaged` and must not be saved, and whether a stack is `long`.
   */
  async load(saved) {
    this.#loading = true;
    whileOpening(true);
    this.showBusy([]);
    this.showProblems([]);
    // Projects saved before types are upgraded first. The damage check compares with the upgrade.
    const { project, moved } = upgrade(saved, this.#definitions);
    for (const [type, shape] of findMissing(project, shapeOf)) definePlaceholder(type, shape);
    let damaged = false;
    // Hidden blocks still get the right size, and the browser draws them only once.
    this.#element.classList.add("is-loading");
    try {
      await withQuickFonts(async () => {
        this.#workspace.setIsReadOnly(false);
        Blockly.serialization.workspaces.load(project, this.#workspace);
        await Blockly.renderManagement.finishQueuedRenders();
      });
      damaged = summarize(project) !== summarize(this.save());
      this.#putBeside(moved);
    } catch (error) {
      console.error(error);
      damaged = true;
    } finally {
      this.#element.classList.remove("is-loading");
    }
    this.#workspace.clearUndo();
    this.#workspace.scrollCenter();
    this.#last = JSON.stringify(this.save());
    // Blockly reports the new blocks a moment later. They aren't changes.
    await new Promise((done) => setTimeout(done));
    this.#workspace.clearUndo();
    this.#loading = false;
    whileOpening(false);
    const kinds = this.#workspace.getAllBlocks(false).map((block) => block.type);
    return {
      damaged,
      missing: kinds.some((kind) => Blockly.Blocks[kind]?.zonkMissing),
      long: longestStack(project) >= SUGGEST_SPLIT_AT,
      moved: moved.length,
    };
  }

  /** Moves blocks that the upgrade took out to just beside the block they came out of. */
  #putBeside(moved) {
    const below = new Map();
    Blockly.Events.disable();
    try {
      for (const { id, from } of moved) {
        const block = this.#workspace.getBlockById(id);
        const parent = this.#workspace.getBlockById(from);
        if (!block || !parent) continue;
        const { x, y } = parent.getRelativeToSurfaceXY();
        const down = below.get(from) ?? 0;
        const spot = new Blockly.utils.Coordinate(x + parent.getHeightWidth().width + 40, y + down);
        block.moveTo(spot);
        // Its note goes just below it, not over the stack it came from.
        const note = block.getIcon(Blockly.icons.IconType.COMMENT);
        const height = block.getHeightWidth().height;
        note?.setBubbleLocation(new Blockly.utils.Coordinate(spot.x, spot.y + height + 12));
        below.set(from, down + height + 12 + (note?.getBubbleSize().height ?? 0) + 32);
      }
    } finally {
      Blockly.Events.enable();
    }
  }

  setReadOnly(on) {
    this.#workspace.setIsReadOnly(on);
  }

  undo() {
    this.#workspace.undo(false);
  }

  redo() {
    this.#workspace.undo(true);
  }

  resize() {
    Blockly.svgResize(this.#workspace);
  }

  /** Puts an outline on the blocks that are running. */
  showBusy(ids) {
    const busy = new Set();
    for (const id of ids) {
      const block = this.#workspace.getBlockById(id);
      // Outlining the numbers inside as well would only be noise.
      if (block && !block.outputConnection) busy.add(id);
    }
    for (const id of new Set([...busy, ...this.#busy])) {
      const block = this.#workspace.getBlockById(id);
      block?.getSvgRoot().classList.toggle("zonk-busy", busy.has(id));
    }
    this.#busy = busy;
  }

  /** Marks blocks that had a problem, with a sign that says what it was. */
  showProblems(problems) {
    const wanted = new Map(problems.filter(({ block }) => block).map(({ block, message }) => [block, message]));
    for (const id of new Set([...wanted.keys(), ...this.#problems.keys()])) {
      if (wanted.get(id) === this.#problems.get(id)) continue;
      const block = this.#workspace.getBlockById(id);
      block?.setWarningText(wanted.get(id) ?? null);
      block?.getSvgRoot().classList.toggle("zonk-problem", wanted.has(id));
    }
    this.#problems = wanted;
  }

  /** Brings a block into view. */
  find(id) {
    if (this.#workspace.getBlockById(id)) this.#workspace.centerOnBlock(id);
  }

  get tunes() {
    return tunesIn(this.#workspace);
  }

  /** Changes the list of tunes, together with whatever else `also` changes. */
  changeTunes(list, also = () => {}) {
    const before = this.tunes;
    Blockly.Events.setGroup(true);
    showTunes(this.#workspace, list);
    Blockly.Events.fire(new TunesChanged(this.#workspace, before, list));
    also();
    Blockly.Events.setGroup(false);
  }

  // Blockly copies one block, and forgets it when another project opens. Here a copy takes
  // everything below it, as in Scratch, and stays in the browser.
  #useOwnClipboard() {
    const registry = Blockly.ShortcutRegistry.registry;
    // A shortcut has to go before another can have its keys.
    const take = (name) => {
      const stock = registry.getRegistry()[name];
      registry.unregister(name);
      return stock;
    };
    const replace = (name, action) => {
      const stock = take(name);
      const callback = (workspace, ...rest) =>
        workspace === this.#workspace && action() ? true : stock.callback(workspace, ...rest);
      registry.register({ ...stock, callback });
    };
    const chosen = () => {
      const block = Blockly.common.getSelected();
      return block instanceof Blockly.BlockSvg && block.workspace === this.#workspace && block.isDeletable()
        ? block
        : null;
    };
    replace("copy", () => this.#copy(chosen()));
    replace("cut", () => {
      const block = chosen();
      if (!this.#copy(block)) return false;
      Blockly.Events.setGroup(true);
      block.dispose(false);
      Blockly.Events.setGroup(false);
      return true;
    });
    replace("duplicate", () => this.#duplicate(chosen()));
    const paste = take("paste");
    registry.register({
      ...paste,
      preconditionFn: (workspace, ...rest) =>
        (!workspace.isReadOnly() && localStorage.getItem(CLIPBOARD) !== null) ||
        paste.preconditionFn(workspace, ...rest),
      callback: (...all) => this.#paste(this.#copied()) || paste.callback(...all),
    });
    const menu = Blockly.ContextMenuRegistry.registry.getItem("blockDuplicate");
    menu.callback = ({ block }) => this.#duplicate(block);
  }

  #take(block) {
    const state = Blockly.serialization.blocks.save(block, { addCoordinates: true, saveIds: false });
    const used = new Set(block.getDescendants(false).map((inside) => inside.getFieldValue("TUNE")));
    return { state, tunes: this.tunes.filter((tune) => used.has(tune.id)) };
  }

  #copy(block) {
    if (!block) return false;
    localStorage.setItem(CLIPBOARD, JSON.stringify(this.#take(block)));
    return true;
  }

  #copied() {
    try {
      return JSON.parse(localStorage.getItem(CLIPBOARD));
    } catch {
      return null;
    }
  }

  #duplicate(block) {
    return block ? this.#paste(this.#take(block)) : false;
  }

  #paste(copied) {
    if (!copied?.state || this.#workspace.isReadOnly()) return false;
    // A copy made before types is upgraded like a saved project.
    const { project } = upgrade({ blocks: { blocks: [copied.state] } }, this.#definitions);
    const [state, ...moved] = project.blocks.blocks;
    for (const [type, shape] of findMissing(project, shapeOf)) definePlaceholder(type, shape);
    Blockly.Events.setGroup(true);
    try {
      const have = new Set(this.tunes.map((tune) => tune.id));
      const extra = copied.tunes.filter((tune) => !have.has(tune.id));
      if (extra.length > 0) this.changeTunes([...this.tunes, ...extra]);
      Blockly.Events.setGroup(true);
      const spot = this.#freeSpot(state);
      const block = Blockly.serialization.blocks.append({ ...state, ...spot }, this.#workspace, { recordUndo: true });
      for (const out of moved) {
        const x = spot.x + (out.x ?? 0) - (state.x ?? 0);
        const y = spot.y + (out.y ?? 0) - (state.y ?? 0);
        Blockly.serialization.blocks.append({ ...out, x, y }, this.#workspace, { recordUndo: true });
      }
      Blockly.common.setSelected(block);
    } finally {
      Blockly.Events.setGroup(false);
    }
    return true;
  }

  /** A place in view where no other stack starts. */
  #freeSpot({ x = 0, y = 0 }) {
    const view = this.#workspace.getMetricsManager().getViewMetrics(true);
    const inView = (across, down) =>
      across >= view.left && across < view.left + view.width - 80 &&
      down >= view.top && down < view.top + view.height - 80;
    if (!inView(x, y)) [x, y] = [view.left + 40, view.top + 40];
    const tops = this.#workspace.getTopBlocks(false).map((block) => block.getRelativeToSurfaceXY());
    while (tops.some((top) => Math.abs(top.x - x) < 20 && Math.abs(top.y - y) < 20)) {
      x += 40;
      y += 40;
    }
    return { x, y };
  }
}

/** Blockly asks for names with the browser's own boxes, which look like an error to a kid. */
function useOwnDialogs() {
  Blockly.dialog.setAlert((words, done) => {
    dialog("Zonk", (close) => [
      make("p", {}, words),
      make("div", { class: "row" }, button("OK", () => close(), "z-stop")),
    ]).then(() => done?.());
  });
  Blockly.dialog.setConfirm((words, done) => {
    confirmWith("Are you sure?", words, "Yes").then(done);
  });
  Blockly.dialog.setPrompt((words, value, done) => {
    askFor(words, { value }).then(done);
  });
}
