// The block area: Blockly, set up for Zonk.

import { zonkBlockTextCss, zonkDark, zonkLight, injectZonkBlockText } from "/brand/blockly-theme.js";
import { defineBlocks, definePlaceholder, shapeOf, useTunes } from "./fields.js";
import { DEFINE, functionList, functionsDrawer, useFunctions } from "./functions.js";
import { kept } from "./kept.js";
import { findMissing, longestStack, summarize } from "./opening.js";
import { askFor, confirmWith, dialog, button, make } from "./page.js";
import { bringAll, carried, projectList } from "./project-list.js";
import { explainRefusals, makeVariable, variablesDrawer, whileOpening } from "./types.js";
import { upgrade } from "./upgrade.js";
import { defineGrowing } from "./grow.js";
import { SWITCH, switchFrom } from "./switch.js";
import { listsDrawer } from "./lists.js";

const Blockly = globalThis.Blockly;
const CLIPBOARD = "clipboard";
const SIZE = "size";
const KEEP_OPEN = "keep-open";
/** In slow motion, a trail fades over the time this many blocks take. */
const TRAIL_BLOCKS = 3;
const [SMALLEST, LARGEST] = [0.5, 2.5];
/** Fields are 36 pixels high. With a finger they have to be bigger to hit. */
const START_SCALE = matchMedia("(pointer: coarse)").matches ? 1.25 : 1;
const SUGGEST_SPLIT_AT = 200;
// How long the blocks must be left alone before a change is reported, in milliseconds.
const NOTICE_AFTER = 300;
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

/** The blocks a kid sees: not the numbers and words in spaces, which are part of their block. */
const seen = (blocks) => blocks.filter((block) => !block.isShadow());

const deleteWords = (count) =>
  count === 1 ? Blockly.Msg.DELETE_BLOCK : Blockly.Msg.DELETE_X_BLOCKS.replace("%1", String(count));

/**
 * Blockly's delete items count the numbers and words in spaces as blocks of their own, so
 * "set count to 1" said "Delete 2 blocks", and they didn't count the stack an event block takes.
 * Count only the blocks that go, as Blockly's own delete picks them.
 */
function countDeletes() {
  const registry = Blockly.ContextMenuRegistry.registry;
  registry.getItem("blockDelete").displayText = ({ block }) => {
    const stays = new Set(staying(block)?.getDescendants(false));
    return deleteWords(seen(block.getDescendants(false)).filter((inside) => !stays.has(inside)).length);
  };
  const all = registry.getItem("workspaceDelete");
  all.displayText = ({ workspace }) => deleteWords(goingAll(workspace).count);
  all.callback = ({ workspace }) => {
    workspace.cancelCurrentGesture();
    const { stacks, count } = goingAll(workspace);
    const go = () => {
      Blockly.Events.setGroup(true);
      for (const stack of stacks) stack.dispose(false, true);
      Blockly.Events.setGroup(false);
    };
    if (count < 2) go();
    else Blockly.dialog.confirm(Blockly.Msg.DELETE_ALL_BLOCKS.replace("%1", String(count)), (sure) => sure && go());
  };
}

/**
 * The first block under one being deleted that stays, with the blocks under it: the stack closes
 * up over the gap. A block with nothing above it, such as an event block, keeps none, so its
 * whole stack goes.
 */
function staying(block) {
  if (!block.previousConnection) return null;
  let next = block.getNextBlock();
  while (next && (next.isShadow() || !next.isMovable())) next = next.getNextBlock();
  return next;
}

/** What deleting everything takes away, as Blockly picks it: blocks that can't be deleted stay. */
function goingAll(workspace) {
  const deletable = (block) => (block.isDeletable() ? [block] : block.getChildren(false).flatMap(deletable));
  const stacks = workspace.getTopBlocks(true).flatMap(deletable);
  return { stacks, count: stacks.reduce((sum, stack) => sum + seen(stack.getDescendants(false)).length, 0) };
}

/** How big a breakpoint's sign is, in the block's own pixels. */
const BREAKPOINT_SIZE = 22;
/**
 * The sign takes presses in a square this big, so it is easy to tap. The square reaches past the
 * sign to its left, where there are no words, and only a little to its right, where the block's
 * words start 7 pixels away. Up and down it stays inside the block's first row.
 */
const BREAKPOINT_TARGET = 44;
const BREAKPOINT_TARGET_RIGHT = 5;
/** An octagon, like a road sign that says to stop, with two bars that say "paused". */
const BREAKPOINT_SHAPE = "M6.4 0h9.2L22 6.4v9.2L15.6 22H6.4L0 15.6V6.4z";
const PAUSE_BARS = "M7.5 6h2.5v10H7.5zM12 6h2.5v10H12z";

/** The sign on a block that is a breakpoint. It isn't saved with the project. */
class BreakpointSign extends Blockly.icons.Icon {
  static TYPE = new Blockly.icons.IconType("zonk_breakpoint");

  constructor(block, remove) {
    super(block);
    this.remove = remove;
  }

  getType() {
    return BreakpointSign.TYPE;
  }

  initView(pointerdown) {
    if (this.svgRoot) return;
    super.initView(pointerdown);
    this.svgRoot.classList.add("zonk-breakpoint-sign");
    const title = Blockly.utils.dom.createSvgElement("title", {}, this.svgRoot);
    title.textContent = "Breakpoint: the project pauses before this block";
    Blockly.utils.dom.createSvgElement(
      "rect",
      {
        class: "zonk-sign-target",
        x: BREAKPOINT_SIZE + BREAKPOINT_TARGET_RIGHT - BREAKPOINT_TARGET,
        y: (BREAKPOINT_SIZE - BREAKPOINT_TARGET) / 2,
        width: BREAKPOINT_TARGET,
        height: BREAKPOINT_TARGET,
      },
      this.svgRoot,
    );
    Blockly.utils.dom.createSvgElement("path", { class: "zonk-sign-back", d: BREAKPOINT_SHAPE }, this.svgRoot);
    Blockly.utils.dom.createSvgElement("path", { class: "zonk-sign-bars", d: PAUSE_BARS }, this.svgRoot);
  }

  getSize() {
    return new Blockly.utils.Size(BREAKPOINT_SIZE, BREAKPOINT_SIZE);
  }

  getWeight() {
    return -10;
  }

  isShownWhenCollapsed() {
    return true;
  }

  onClick() {
    this.remove();
  }
}

/** The longest description of a block, in letters. */
const MOST_WORDS = 60;

/**
 * A block's own words and what is in its slots, without the blocks inside a loop or an "if",
 * so "repeat 10" isn't followed by everything it repeats.
 */
function ownWords(block) {
  const parts = [];
  for (const input of block.inputList) {
    if (input.connection?.type === Blockly.ConnectionType.NEXT_STATEMENT) break;
    for (const field of input.fieldRow) {
      const text = field.getText();
      if (text) parts.push(text);
    }
    const inside = input.connection?.targetBlock();
    if (inside) parts.push(inside.toString(MOST_WORDS));
  }
  const words = parts.join(" ");
  return words.length > MOST_WORDS ? `${words.slice(0, MOST_WORDS - 1)}…` : words;
}

/**
 * Any block a kid placed can be a breakpoint: an event block pauses its stack as it starts, and a
 * value block pauses before it is worked out. Not one in a drawer, or the shadow that fills a slot.
 */
const canPauseAt = (block) => Boolean(block) && !block.isInFlyout && !block.isShadow();

/** A project's tunes, saved with its blocks. */
const tuneList = projectList("zonk_tunes", {
  key: "tunes",
  follow(workspace) {
    for (const block of workspace.getAllBlocks(false)) block.getField("TUNE")?.refresh?.();
  },
  usedBy(workspace, blocks) {
    const used = new Set(blocks.map((one) => one.getFieldValue("TUNE")));
    return tunesIn(workspace).filter((tune) => used.has(tune.id));
  },
  bring(workspace, copied) {
    const have = new Set(tunesIn(workspace).map((tune) => tune.id));
    const extra = copied.filter((tune) => !have.has(tune.id));
    if (extra.length > 0) changeTunes(workspace, [...tunesIn(workspace), ...extra]);
  },
});
const tunesIn = (workspace) => tuneList.of(workspace);
// Samples in the lessons name tunes too, without an editor to open them.
useTunes(tunesIn, () => {});

/** Changes the list of tunes, together with whatever else `also` changes. */
function changeTunes(workspace, list, also = () => {}) {
  Blockly.Events.setGroup(true);
  tuneList.change(workspace, list);
  also();
  Blockly.Events.setGroup(false);
}

/** The lists that go along with copied blocks, in the order they are added to a project. */
const CARRIED = [tuneList, functionList];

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
  #noticing = null;
  #last = "";
  #loading = false;
  #busy = new Set();
  /** The blocks that keep their colors in slow motion. */
  #lit = new Set();
  #problems = new Map();
  #breakpoints = new Set();
  #paused = null;
  #breakpointsChanged = () => {};
  /** The `Blocks` of each block area, so a menu item or a shortcut finds the one it was used on. */
  static #all = new WeakMap();

  // Menu items and shortcuts belong to the whole page, so they are set up once, when this script
  // loads. Each finds the `Blocks` it is for from the block area it was used on.
  static {
    Blocks.#offerBreakpoints();
    Blocks.#useOwnClipboard();
    countDeletes();
  }

  /**
   * `changed(workspace)` is called after each real change. `openTune` opens the tune grid, and
   * `refused(words)` says why a block didn't fit where it was dropped.
   */
  constructor(element, { blocks, grows, toolbox }, { changed, openTune, refused }) {
    this.#element = element;
    this.#definitions = blocks;
    this.#changed = changed;
    defineAll({ blocks, grows });
    // The Variables drawer shows the variables there are, so it is made each time it opens.
    const variables = toolbox.contents.find((drawer) => drawer.toolboxitemid === "drawer-variables");
    const drawVariables = variablesDrawer(variables?.contents ?? []);
    if (variables) {
      variables.custom = "ZONK_VARIABLES";
      delete variables.contents;
    }
    // So is the Lists drawer: some of its blocks name a variable.
    const made = [["drawer-lists", "ZONK_LISTS", listsDrawer]]
      .map(([id, name, draw]) => {
        const drawer = toolbox.contents.find((found) => found.toolboxitemid === id);
        if (!drawer) return null;
        const drawn = draw(drawer.contents ?? []);
        drawer.custom = name;
        delete drawer.contents;
        return [name, drawn];
      })
      .filter(Boolean);
    const drawFunctions = functionsDrawer(toolbox);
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
      // The wheel scrolls the blocks. With Ctrl it zooms them: see #zoomWithWheel.
      move: { scrollbars: true, drag: true, wheel: true },
      zoom: { controls: true, pinch: true, startScale: START_SCALE, maxScale: LARGEST, minScale: SMALLEST },
    });
    Blocks.#all.set(this.#workspace, this);
    // Whoever has only the element, such as a test in a real browser, finds its `Blocks` here.
    element.zonkBlocks = this;
    this.#setUpDrawer();
    this.#rememberSize();
    this.#zoomWithWheel();
    this.#fitWithCenterButton();
    for (const [place, item] of this.#workspace.getToolbox().getToolboxItems().entries()) {
      const blocksStyle = toolbox.contents[place].categorystyle.replace("_category", "_blocks");
      item.getDiv().classList.toggle("is-bright", zonkBlockTextCss.includes(`.${blocksStyle} `));
    }
    dark.addEventListener("change", () => {
      this.#workspace.setTheme(dark.matches ? zonkDark : zonkLight);
    });
    this.#workspace.registerToolboxCategoryCallback("ZONK_VARIABLES", drawVariables);
    for (const [name, drawn] of made) this.#workspace.registerToolboxCategoryCallback(name, drawn);
    this.#workspace.registerButtonCallback("zonk_new_variable", async () => {
      if (!(await makeVariable(this.#workspace))) return;
      // The drawer shows the new variable at once, in its type's shape.
      const toolbox = this.#workspace.getToolbox();
      const drawer = toolbox.getToolboxItemById("drawer-variables");
      if (toolbox.getSelectedItem() === drawer) toolbox.refreshSelection();
      else toolbox.setSelectedItem(drawer);
    });
    useFunctions(this.#workspace, drawFunctions, { place: (found) => this.#placeFunction(found) });
    explainRefusals(this.#workspace, (words) => refused?.(words));
    this.#workspace.addChangeListener((event) => {
      if (event.isUiEvent || this.#loading) return;
      // Reporting a change saves every block, so it waits until the changes stop for a moment.
      clearTimeout(this.#noticing);
      this.#noticing = setTimeout(() => this.noticeChange(), NOTICE_AFTER);
    });
    this.#forgetBreakpoints();
  }

  /** Adds "Add breakpoint" to the menu of a block in any block area. */
  static #offerBreakpoints() {
    const of = (block) => Blocks.#all.get(block?.workspace);
    Blockly.ContextMenuRegistry.registry.register({
      id: "zonkBreakpoint",
      scopeType: Blockly.ContextMenuRegistry.ScopeType.BLOCK,
      weight: 0,
      displayText: ({ block }) => (of(block)?.#breakpoints.has(block.id) ? "Remove breakpoint" : "Add breakpoint"),
      preconditionFn: ({ block }) => (canPauseAt(block) && of(block) ? "enabled" : "hidden"),
      callback: ({ block }) => of(block)?.toggleBreakpoint(block.id),
    });
  }

  /** Forgets the breakpoints of deleted blocks. */
  #forgetBreakpoints() {
    this.#workspace.addChangeListener((event) => {
      if (event.type !== Blockly.Events.BLOCK_DELETE || this.#loading) return;
      const gone = event.ids.filter((id) => this.#breakpoints.has(id));
      if (gone.length === 0) return;
      for (const id of gone) this.#breakpoints.delete(id);
      this.#breakpointsChanged(this.breakpoints);
    });
  }

  /** Opens the drawer with a new function's blocks, and puts its function block in view beside it. */
  #placeFunction(found) {
    const toolbox = this.#workspace.getToolbox();
    const drawer = toolbox.getToolboxItemById("drawer-functions");
    if (toolbox.getSelectedItem() !== drawer) toolbox.setSelectedItem(drawer);
    const view = this.#workspace.getMetricsManager().getViewMetrics(true);
    // The caller groups this with making the function, so one Undo takes both away.
    const state = { type: DEFINE, fields: { FUNCTION: found.id }, x: view.left, y: view.top };
    const block = Blockly.serialization.blocks.append(state, this.#workspace, { recordUndo: true });
    // The drawer no longer offers the function block, which is in the project now, so it may be
    // narrower. Only then is it measured.
    toolbox.refreshSelection();
    // A drawer that closes by itself lies over the left of the blocks, so the block goes beside it.
    const flyout = toolbox.getFlyout();
    const covered = flyout.isVisible() && flyout.autoClose ? flyout.getWidth() / this.#workspace.scale : 0;
    const spot = this.#freeSpot({ x: view.left + covered + 40, y: view.top + 40 }, block);
    block.moveTo(new Blockly.utils.Coordinate(spot.x, spot.y));
    Blockly.common.setSelected(block);
  }

  /** `changed(ids)` is called when a breakpoint is added or removed here. */
  onBreakpoints(changed) {
    this.#breakpointsChanged = changed;
  }

  /** The blocks the project pauses before. */
  get breakpoints() {
    return [...this.#breakpoints];
  }

  /** Sets the breakpoints, leaving out blocks that aren't here or can't be one. */
  setBreakpoints(ids) {
    const wanted = new Set(ids.filter((id) => canPauseAt(this.#workspace.getBlockById(id))));
    for (const id of new Set([...wanted, ...this.#breakpoints])) {
      const block = this.#workspace.getBlockById(id);
      if (!block) continue;
      const sign = block.getIcon(BreakpointSign.TYPE);
      if (wanted.has(id) && !sign) {
        block.addIcon(new BreakpointSign(block, () => this.toggleBreakpoint(id)));
      } else if (!wanted.has(id) && sign) {
        block.removeIcon(BreakpointSign.TYPE);
      }
    }
    this.#breakpoints = wanted;
  }

  toggleBreakpoint(id) {
    const next = new Set(this.#breakpoints);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    this.setBreakpoints([...next]);
    this.#breakpointsChanged(this.breakpoints);
  }

  /** Marks the block a paused project does next, or none. */
  showPaused(id) {
    if (id === this.#paused) return;
    this.#workspace.getBlockById(this.#paused)?.getSvgRoot().classList.remove("zonk-paused");
    this.#workspace.getBlockById(id)?.getSvgRoot().classList.add("zonk-paused");
    this.#paused = id;
    this.#light();
  }

  /** A block's words, such as "turn light D16 on", or `null` if it isn't here. */
  describe(id) {
    const block = this.#workspace.getBlockById(id);
    return block ? ownWords(block) : null;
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
    this.keepOpen(kept.get(KEEP_OPEN) === "yes");
  }

  get keepsOpen() {
    return !this.#workspace.getToolbox().getFlyout().autoClose;
  }

  /** Whether the drawer stays open after a block is dragged out. */
  keepOpen(on) {
    kept.set(KEEP_OPEN, on ? "yes" : "no");
    const toolbox = this.#workspace.getToolbox();
    toolbox.getFlyout().setAutoClose(!on);
    if (!on) toolbox.clearSelection();
    else if (!toolbox.getSelectedItem()) {
      toolbox.setSelectedItem(toolbox.getPreviouslySelectedItem() ?? toolbox.getToolboxItems()[0]);
    }
    this.resize();
  }

  /**
   * Ctrl and the wheel, or Cmd on a Mac, zoom the blocks around the pointer, and not the whole
   * page. A trackpad pinch arrives the same way. Blockly's own wheel zoom takes two of the
   * buttons' steps for each turn of a mouse wheel, so one turn here is one step at most, and a
   * pinch's small moves stay smooth.
   */
  #zoomWithWheel() {
    const workspace = this.#workspace;
    const svg = workspace.getParentSvg();
    svg.addEventListener(
      "wheel",
      (event) => {
        if (!(event.ctrlKey || event.metaKey)) return;
        event.preventDefault();
        event.stopPropagation();
        if (Blockly.Gesture.inProgress()) return;
        const turned = -Blockly.browserEvents.getScrollDeltaPixels(event).y / 50;
        const step = Math.max(-1, Math.min(1, turned));
        const at = Blockly.browserEvents.mouseToSvg(event, svg, workspace.getInverseScreenCTM());
        workspace.zoom(at.x, at.y, step);
      },
      { capture: true, passive: false },
    );
  }

  /**
   * The button above "+" and "−" brings every block into view. Blockly's own only goes back to the
   * starting size, in the middle, which leaves a big project half off the screen. This one makes
   * the blocks as small as it takes to show them all, and never bigger than they start.
   */
  #fitWithCenterButton() {
    const workspace = this.#workspace;
    const button = workspace.getParentSvg().querySelector(".blocklyZoomReset");
    const fit = (event) => {
      // Blockly listens on the button itself too. This stops its own answer from running after.
      event.stopImmediatePropagation();
      event.preventDefault();
      workspace.markFocused();
      const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
      if (!calm) workspace.beginCanvasTransition();
      workspace.zoomToFit();
      if (workspace.getScale() > START_SCALE) {
        workspace.setScale(START_SCALE);
        workspace.scrollCenter();
      }
      if (!calm) setTimeout(() => workspace.endCanvasTransition(), 500);
    };
    button.addEventListener("pointerdown", fit, { capture: true });
    button.addEventListener(
      "keydown",
      (event) => {
        if (event.key === "Enter" || event.key === " ") fit(event);
      },
      { capture: true },
    );
  }

  /** Opens with the size that was last chosen in this browser. */
  #rememberSize() {
    const size = Number(kept.get(SIZE));
    if (size >= SMALLEST && size <= LARGEST) this.#workspace.setScale(size);
    // Blockly reports a zoom and a scroll soon after it as one change, whose old size is already
    // the new one. So each change is compared with the last size seen, not its own old size.
    let seen = this.#workspace.getScale();
    this.#workspace.addChangeListener((event) => {
      if (event.type === Blockly.Events.VIEWPORT_CHANGE && event.scale !== seen) {
        seen = event.scale;
        kept.set(SIZE, event.scale);
      }
    });
  }

  /** Reports a change at once. Otherwise it is reported a moment after the changes stop. */
  noticeChange() {
    clearTimeout(this.#noticing);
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
    this.#breakpoints.clear();
    this.#paused = null;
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
    this.#light();
  }

  /**
   * In slow motion, with `seconds` before each block, every block rests in gray except the ones
   * running. One that stops running fades back over a few of those waits, so the trail is about
   * as many blocks long at any speed. `null` is full speed.
   */
  showSlow(seconds) {
    const area = this.#workspace.getInjectionDiv();
    const on = typeof seconds === "number";
    if (on) area.style.setProperty("--trail", `${Math.round(TRAIL_BLOCKS * seconds * 10) / 10}s`);
    if (area.classList.contains("zonk-slow") === on) return;
    // Going in or out of slow motion changes every block at once. Only a trail fades.
    for (const fading of area.querySelectorAll(".zonk-fading")) fading.classList.remove("zonk-fading");
    area.classList.toggle("zonk-slow", on);
  }

  /**
   * Marks the blocks that keep their colors in slow motion: the ones running or paused at, and
   * the blocks that fill their spaces, which run with them.
   */
  #light() {
    const lit = new Set();
    const add = (block) => {
      if (!block || lit.has(block.id)) return;
      lit.add(block.id);
      for (const input of block.inputList) {
        const inside = input.connection?.targetBlock();
        if (inside?.outputConnection) add(inside);
      }
    };
    for (const id of [...this.#busy, this.#paused]) add(id ? this.#workspace.getBlockById(id) : null);
    for (const id of new Set([...lit, ...this.#lit])) {
      const classes = this.#workspace.getBlockById(id)?.getSvgRoot().classList;
      classes?.toggle("zonk-lit", lit.has(id));
      // A block that stops running fades back to gray, leaving a trail.
      classes?.toggle("zonk-fading", !lit.has(id));
    }
    this.#lit = lit;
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
    changeTunes(this.#workspace, list, also);
  }

  // Blockly copies one block, and forgets it when another project opens. Here a copy takes
  // everything below it, as in Scratch, and stays in the browser.
  static #useOwnClipboard() {
    const registry = Blockly.ShortcutRegistry.registry;
    // A shortcut has to go before another can have its keys.
    const take = (name) => {
      const stock = registry.getRegistry()[name];
      registry.unregister(name);
      return stock;
    };
    const replace = (name, action) => {
      const stock = take(name);
      const callback = (workspace, ...rest) => {
        const mine = Blocks.#all.get(workspace);
        return mine && action(mine) ? true : stock.callback(workspace, ...rest);
      };
      registry.register({ ...stock, callback });
    };
    const chosen = (mine) => {
      const block = Blockly.common.getSelected();
      // A function block isn't copied, so each function has one.
      return block instanceof Blockly.BlockSvg && block.workspace === mine.#workspace && block.isDeletable() &&
        block.type !== DEFINE
        ? block
        : null;
    };
    replace("copy", (mine) => mine.#copy(chosen(mine)));
    replace("cut", (mine) => {
      const block = chosen(mine);
      if (!mine.#copy(block)) return false;
      Blockly.Events.setGroup(true);
      block.dispose(false);
      Blockly.Events.setGroup(false);
      return true;
    });
    replace("duplicate", (mine) => mine.#duplicate(chosen(mine)));
    const paste = take("paste");
    registry.register({
      ...paste,
      preconditionFn: (workspace, ...rest) =>
        (Blocks.#all.has(workspace) && !workspace.isReadOnly() && kept.get(CLIPBOARD) !== null) ||
        paste.preconditionFn(workspace, ...rest),
      callback: (workspace, ...rest) => {
        const mine = Blocks.#all.get(workspace);
        return mine?.#paste(mine.#copied()) || paste.callback(workspace, ...rest);
      },
    });
    const menu = Blockly.ContextMenuRegistry.registry.getItem("blockDuplicate");
    const duplicate = menu.callback;
    menu.callback = (scope, ...rest) => {
      const mine = Blocks.#all.get(scope.block?.workspace);
      return mine ? mine.#duplicate(scope.block) : duplicate(scope, ...rest);
    };
  }

  #take(block) {
    const state = Blockly.serialization.blocks.save(block, { addCoordinates: true, saveIds: false });
    return { state, ...carried(CARRIED, this.#workspace, block.getDescendants(false)) };
  }

  #copy(block) {
    if (!block) return false;
    kept.setJson(CLIPBOARD, this.#take(block));
    return true;
  }

  #copied() {
    return kept.json(CLIPBOARD);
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
      bringAll(CARRIED, this.#workspace, copied);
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
  #freeSpot({ x = 0, y = 0 }, leaving = null) {
    const view = this.#workspace.getMetricsManager().getViewMetrics(true);
    const inView = (across, down) =>
      across >= view.left && across < view.left + view.width - 80 &&
      down >= view.top && down < view.top + view.height - 80;
    if (!inView(x, y)) [x, y] = [view.left + 40, view.top + 40];
    const others = this.#workspace.getTopBlocks(false).filter((block) => block !== leaving);
    const tops = others.map((block) => block.getRelativeToSurfaceXY());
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

/** How big blocks are in a lesson, where the editor's are 1. */
const SAMPLE_SCALE = 0.75;
/** Room around a sample's blocks, in pixels. */
const SAMPLE_EDGE = 8;

/** Makes every block the Pi lists: the ones it defines whole, and the ones that grow. */
function defineAll({ blocks, grows }) {
  defineBlocks(blocks);
  defineGrowing(grows, { [SWITCH]: switchFrom });
}

/** Gets this Pi's blocks ready on a page without the editor, such as the lessons page. */
export function defineAlone(list) {
  defineAll(list);
  injectZonkBlockText();
}

/**
 * Draws a sample in a lesson as blocks, sized to fit them. They can't be moved or reached: the
 * page reads the sample's text to screen readers instead. Returns what puts the blocks away.
 */
export async function drawSample(element, project) {
  // Blockly makes each new area the main one, which the editor's keys act on, so it goes back.
  const main = Blockly.getMainWorkspace();
  const workspace = Blockly.inject(element, {
    theme: dark.matches ? zonkDark : zonkLight,
    renderer: "zonk",
    plugins: { connectionChecker: "zonk" },
    media: "/blockly/media/",
    sounds: false,
    move: { scrollbars: false, drag: false, wheel: false },
    zoom: { controls: false, wheel: false, pinch: false, startScale: SAMPLE_SCALE },
  });
  if (main && main !== workspace) Blockly.common.setMainWorkspace(main);
  const follow = () => workspace.setTheme(dark.matches ? zonkDark : zonkLight);
  dark.addEventListener("change", follow);
  const putAway = () => {
    dark.removeEventListener("change", follow);
    workspace.dispose();
  };
  try {
    Blockly.serialization.workspaces.load(project, workspace);
    // One stack under the other. Only blocks that can move are moved, so this comes first.
    workspace.cleanUp();
    workspace.setIsReadOnly(true);
    await Blockly.renderManagement.finishQueuedRenders();
    const box = workspace.getBlocksBoundingBox();
    const { scale } = workspace;
    element.style.width = `${Math.ceil((box.right - box.left) * scale + 2 * SAMPLE_EDGE)}px`;
    element.style.height = `${Math.ceil((box.bottom - box.top) * scale + 2 * SAMPLE_EDGE)}px`;
    Blockly.svgResize(workspace);
    workspace.translate(SAMPLE_EDGE - box.left * scale, SAMPLE_EDGE - box.top * scale);
  } catch (error) {
    putAway();
    throw error;
  }
  return putAway;
}

