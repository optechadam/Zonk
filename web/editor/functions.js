// Functions: a student names a group of blocks and uses it like any other block. A function has
// typed inputs, or none, and gives back a value of one type, or nothing. The project keeps its
// functions in a list beside its variables and tunes. Blocks name a function or an input by its
// ID, so renaming one changes nothing else in the saved file.

import { button, confirmWith, dialog, make } from "./page.js";
import { projectList } from "./project-list.js";
import { NUMBER, SHADOWS, nameOf } from "./type-list.js";
import { isOpening, retypeSpace, suggestName, typeChoices } from "./types.js";

const Blockly = globalThis.Blockly;
const STYLE = "functions_blocks";
const MOST_LETTERS = 40;
/** The block that makes a function, and the two that use one. */
export const DEFINE = "zonk_function";
const CALLS = ["zonk_call", "zonk_call_value"];
/** Blocks that name one of a function's inputs. */
const INPUT_BLOCKS = ["zonk_input", "zonk_set_input", "zonk_change_input"];

/** The functions of a workspace, or of the one a drawer belongs to. */
export const functionsIn = (workspace) => functionList.of(workspace);
const findFunction = (workspace, id) => functionsIn(workspace).find((found) => found.id === id) ?? null;

/** The function an input belongs to, with the input. */
function inputOf(workspace, id) {
  for (const owner of functionsIn(workspace)) {
    const input = owner.inputs.find((found) => found.id === id);
    if (input) return { owner, input };
  }
  return null;
}

/** Brings every block that names a function up to date with the list. */
function followFunctions(workspace) {
  // Blocks only follow the list here. The change itself is the event that undoes it.
  Blockly.Events.disable();
  try {
    for (const block of workspace.getAllBlocks(false)) block.zonkFollowFunction?.();
  } finally {
    Blockly.Events.enable();
  }
  const toolbox = workspace.getToolbox?.();
  if (toolbox?.getSelectedItem()?.getId?.() === "drawer-functions") toolbox.refreshSelection();
}

/** A project's functions, saved with its blocks. */
export const functionList = projectList("zonk_functions", {
  key: "functions",
  follow: followFunctions,
  usedBy: (workspace, blocks) => functionsUsedBy(workspace, blocks),
  bring: (workspace, copied) => addFunctions(workspace, copied),
});

/** Changes the list of functions, as an edit that can be undone. */
const changeFunctions = (workspace, list) => functionList.change(workspace, list);

/** The space between a piece's words and its ends, in workspace pixels. */
const PIECE_PADDING = 6;

/**
 * One input of a function, or what it gives back, drawn on the function block in the shape of
 * its type, as the input's own block is: round for a number, square for a string and six-sided
 * for a boolean. It has the input block's color and outline, so it reads as that block.
 */
class FieldPiece extends Blockly.Field {
  EDITABLE = false;
  SERIALIZABLE = false;

  constructor(words, type) {
    super(words);
    this.zonkType = type;
  }

  initView() {
    this.zonkOutline = Blockly.utils.dom.createSvgElement("path", { class: "zonk-piece" }, this.fieldGroup_);
    this.createTextElement_();
  }

  /** The renderer's shape for this type, as it draws the input's own block. */
  zonkShape() {
    return this.getConstants().shapeOfType(this.zonkType);
  }

  updateSize_() {
    const shape = this.zonkShape();
    const constants = this.getConstants();
    const side = shape.width(Math.max(constants.FIELD_TEXT_HEIGHT, constants.FIELD_BORDER_RECT_HEIGHT));
    super.updateSize_(side + PIECE_PADDING);
    const { width, height } = this.size_;
    const ends = shape.width(height);
    this.zonkOutline?.setAttribute("d", `M${ends} 0H${width - ends}${shape.pathRightDown(height)}H${ends}${shape.pathUp(height)}z`);
  }

  applyColour() {
    const style = this.getSourceBlock()?.style;
    if (!style || !this.zonkOutline) return;
    this.zonkOutline.setAttribute("fill", style.colourPrimary);
    this.zonkOutline.setAttribute("stroke", style.colourTertiary);
  }
}

/** Puts a piece for each input on a function block, then "gives" and a piece for what it gives. */
function drawPieces(block, found) {
  const top = block.getInput("TOP");
  if (!top) return;
  for (const field of [...top.fieldRow]) {
    if (field.name?.startsWith("PIECE_") || field.name?.startsWith("GIVES")) top.removeField(field.name, true);
  }
  for (const input of found?.inputs ?? []) top.appendField(new FieldPiece(input.name, input.type), `PIECE_${input.id}`);
  if (found?.gives) {
    top.appendField("gives", "GIVES");
    top.appendField(new FieldPiece(nameOf(found.gives), found.gives), "GIVES_PIECE");
  }
}

/** A field that names a function or an input by its ID, and shows its name. */
class FieldNamed extends Blockly.FieldLabelSerializable {
  constructor(name) {
    super("");
    this.zonkName = name;
  }

  getText_() {
    return this.zonkName(this.getSourceBlock()?.workspace, this.getValue());
  }

  doValueUpdate_(id) {
    super.doValueUpdate_(id);
    this.getSourceBlock()?.zonkFollowFunction?.();
  }
}

const functionField = () => new FieldNamed((workspace, id) => findFunction(workspace, id)?.name ?? "missing function");
const inputField = () => new FieldNamed((workspace, id) => inputOf(workspace, id)?.input.name ?? "missing input");

/** The function a block is inside, if it is under a function block. */
function enclosing(block) {
  const top = block.getRootBlock();
  return top.type === DEFINE ? findFunction(block.workspace, top.getFieldValue("FUNCTION")) : null;
}

/** Makes a space take a type, with a typing box of that type, unless a project is opening. */
const fillSpace = (input, type) => retypeSpace(input, type, { fillEmpty: true });

function redraw(block) {
  if (block.rendered) block.queueRender();
}

Blockly.Blocks[DEFINE] = {
  zonkShape: "statement",
  zonkSlots: new Map(),
  init() {
    this.appendDummyInput("TOP")
      .appendField("function")
      .appendField(functionField(), "FUNCTION");
    this.setNextStatement(true);
    this.setStyle(STYLE);
    this.setTooltip(() => {
      const found = findFunction(this.workspace, this.getFieldValue("FUNCTION"));
      if (!found) return "";
      return `Build ${found.name}'s blocks under this. Right-click it to change its name or inputs.`;
    });
  },
  zonkFollowFunction() {
    drawPieces(this, findFunction(this.workspace, this.getFieldValue("FUNCTION")));
    this.getField("FUNCTION")?.forceRerender();
    redraw(this);
  },
  // Each function has one function block, so it isn't copied.
  isCopyable() {
    return false;
  },
  isDuplicatable() {
    return false;
  },
};

/**
 * A block that calls a function. In a space it gives back the function's answer; in a stack it
 * calls any function, and ignores the answer of one that gives something back.
 */
const useBlock = (value) => ({
  zonkShape: value ? "value" : "statement",
  zonkSlots: new Map(),
  init() {
    this.appendDummyInput("NAME").appendField("call").appendField(functionField(), "FUNCTION");
    this.setStyle(STYLE);
    this.setInputsInline(true);
    if (value) {
      this.setOutput(true);
    } else {
      this.setPreviousStatement(true);
      this.setNextStatement(true);
    }
    this.setTooltip(() => {
      const found = findFunction(this.workspace, this.getFieldValue("FUNCTION"));
      if (!found) return "This project doesn't have this function any more.";
      let gives = "";
      if (found.gives) {
        gives = value
          ? ` and gives back a ${nameOf(found.gives)}`
          : `. The ${nameOf(found.gives)} it gives back is ignored. To use it, take the call block that fits in a space instead`;
      }
      return `Runs ${found.name}${gives}. Each input gets a copy of what you put in it.`;
    });
  },
  zonkFollowFunction() {
    const found = findFunction(this.workspace, this.getFieldValue("FUNCTION"));
    const inputs = found?.inputs ?? [];
    const wanted = new Set(inputs.map((input) => `IN_${input.id}`));
    for (const input of [...this.inputList]) {
      if (input.name.startsWith("IN_") && !wanted.has(input.name)) this.removeInput(input.name);
    }
    for (const input of inputs) {
      const name = `IN_${input.id}`;
      const slot = this.getInput(name) ?? this.appendValueInput(name).appendField(new Blockly.FieldLabel(""), `LABEL_${input.id}`);
      this.getField(`LABEL_${input.id}`).setValue(input.name);
      fillSpace(slot, input.type);
      // In the order the function lists them.
      this.moveInputBefore(name, null);
    }
    if (value) this.setOutput(true, found?.gives ?? null);
    this.getField("FUNCTION")?.forceRerender();
    redraw(this);
  },
});
Blockly.Blocks.zonk_call = useBlock(false);
Blockly.Blocks.zonk_call_value = useBlock(true);

/** What a block that names an input says when its input is pointed at. */
function inputTip(block) {
  const found = inputOf(block.workspace, block.getFieldValue("INPUT"));
  if (!found) return "This input isn't in any function any more.";
  const { owner, input } = found;
  return `${input.name} is a ${nameOf(input.type)} input of ${owner.name}, so it only works inside ${owner.name}'s blocks. It's a copy of what was put in.`;
}

Blockly.Blocks.zonk_input = {
  zonkShape: "value",
  zonkSlots: new Map(),
  init() {
    this.appendDummyInput().appendField(inputField(), "INPUT");
    this.setOutput(true);
    this.setStyle(STYLE);
    this.setTooltip(() => inputTip(this));
  },
  zonkFollowFunction() {
    this.setOutput(true, inputOf(this.workspace, this.getFieldValue("INPUT"))?.input.type ?? null);
    this.getField("INPUT")?.forceRerender();
    redraw(this);
  },
};

Blockly.Blocks.zonk_set_input = {
  zonkShape: "statement",
  zonkSlots: new Map([["VALUE", "value"]]),
  init() {
    this.appendValueInput("VALUE").appendField("set").appendField(inputField(), "INPUT").appendField("to");
    this.setPreviousStatement(true);
    this.setNextStatement(true);
    this.setInputsInline(true);
    this.setStyle(STYLE);
    this.setTooltip(() => `${inputTip(this)} Setting it doesn't change what was put in.`);
  },
  zonkFollowFunction() {
    const type = inputOf(this.workspace, this.getFieldValue("INPUT"))?.input.type ?? null;
    fillSpace(this.getInput("VALUE"), type);
    this.getField("INPUT")?.forceRerender();
  },
};

Blockly.Blocks.zonk_change_input = {
  zonkShape: "statement",
  zonkSlots: new Map([["DELTA", "value"]]),
  init() {
    this.appendValueInput("DELTA").setCheck(NUMBER).appendField("change").appendField(inputField(), "INPUT").appendField("by");
    this.setPreviousStatement(true);
    this.setNextStatement(true);
    this.setInputsInline(true);
    this.setStyle(STYLE);
    this.setTooltip(() => `${inputTip(this)} Use a minus number to take away.`);
  },
  zonkFollowFunction() {
    this.getField("INPUT")?.forceRerender();
  },
};

/** Return takes the type its function gives back, wherever it is put. */
Blockly.Blocks.zonk_return_value = {
  zonkShape: "statement",
  zonkSlots: new Map([["VALUE", "value"]]),
  init() {
    this.appendValueInput("VALUE").appendField("return");
    this.setPreviousStatement(true);
    this.setStyle(STYLE);
    this.setTooltip(() => {
      const found = enclosing(this);
      const what = found?.gives ? `a ${nameOf(found.gives)}, as ${found.name} gives back` : "a value of the function's type";
      return `Ends the function and gives back this value. Only ${what} fits.`;
    });
    this.setOnChange((event) => {
      if (this.isInFlyout || this.isDeadOrDying() || isOpening()) return;
      if (event.type === Blockly.Events.BLOCK_MOVE || event.type === Blockly.Events.BLOCK_CREATE) this.zonkFollowFunction();
    });
  },
  zonkFollowFunction() {
    if (this.isInFlyout) return;
    const type = enclosing(this)?.gives ?? null;
    const slot = this.getInput("VALUE");
    if ((slot.connection.getCheck()?.[0] ?? null) === type) return;
    fillSpace(slot, type);
  },
};

Blockly.Blocks.zonk_return = {
  zonkShape: "statement",
  zonkSlots: new Map(),
  init() {
    this.appendDummyInput().appendField("return");
    this.setPreviousStatement(true);
    this.setStyle(STYLE);
    this.setTooltip("Ends the function here. For a function that gives nothing back.");
  },
};

/** The blocks that use a function, leaving out any in its own blocks, which go with it. */
function usersOf(define) {
  const id = define.getFieldValue("FUNCTION");
  return define.workspace.getAllBlocks(false).filter((block) =>
    CALLS.includes(block.type) && block.getFieldValue("FUNCTION") === id && block.getRootBlock() !== define);
}

const definitionOf = (workspace, id) =>
  workspace.getTopBlocks(false).find((block) => block.type === DEFINE && block.getFieldValue("FUNCTION") === id) ?? null;

const blocksWord = (count) => (count === 1 ? "1 block" : `${count} blocks`);

/** Asks for a function's name, inputs and what it gives back. `found` is one to change. */
function askFunction(workspace, found = null) {
  const others = functionsIn(workspace).filter((other) => other.id !== found?.id);
  return dialog(found ? `Change ${found.name}` : "Make a function", (close) => {
    const name = make("input", { id: "function-name", maxlength: MOST_LETTERS, autofocus: true, autocomplete: "off" });
    name.value = found?.name ?? "";
    const problem = make("p", { class: "problem", role: "alert" });
    const rows = make("ol", { class: "function-inputs" });
    const inputs = [];
    // Each row's id and radio groups come from a count that only goes up, so a row added after
    // one is removed never shares them. What a row is read out as follows its place instead.
    let made = 0;
    const renumber = () => inputs.forEach((row, at) => {
      row.box.setAttribute("aria-label", `Name of input ${at + 1}`);
      row.legend.textContent = `Type of input ${at + 1}`;
    });
    const addInput = (input) => {
      const row = { id: input?.id ?? null, type: input?.type ?? NUMBER };
      made += 1;
      const number = made;
      const box = make("input", { id: `input-name-${number}`, maxlength: MOST_LETTERS, autocomplete: "off" });
      const taken = () => inputs.filter((other) => other !== row).map((other) => other.box.value.trim());
      box.value = input?.name ?? suggestName(row.type, taken());
      row.box = box;
      // An input that exists keeps its type, so nothing changes shape under the blocks: it shows
      // that one type, which can't be changed.
      const kept = () => [make("fieldset", { class: "types" },
        make("legend", { class: "z-unseen" }),
        make("label", { class: "type-choice" },
          make("input", { type: "radio", name: `input-type-${number}`, value: input.type, checked: true, disabled: true }),
          make("span", {}, nameOf(input.type))))];
      const choices = input ? kept() : typeChoices({
        name: `input-type-${number}`, itemName: `input-list-item-${number}`, legend: "", unseen: true, picked: row.type,
        onpick(type) {
          if (box.value === suggestName(row.type, taken())) box.value = suggestName(type, taken());
          row.type = type;
        },
      });
      row.legend = choices[0].querySelector("legend");
      const element = make("li", { class: "function-input" },
        box,
        ...choices,
        button("Remove", () => {
          const at = inputs.indexOf(row);
          inputs.splice(at, 1);
          element.remove();
          renumber();
          // The keyboard goes on to the row that took its place, or to "Add an input".
          (inputs[at]?.box ?? add).focus();
        }));
      row.element = element;
      inputs.push(row);
      rows.append(element);
      renumber();
      return box;
    };
    const add = button("Add an input", () => addInput(null).focus());
    for (const input of found?.inputs ?? []) addInput(input);
    let gives = found?.gives ?? null;
    const givesPart = found
      ? make("p", { class: "hint" }, `${found.name} gives back ${found.gives ? `a ${nameOf(found.gives)}` : "nothing"}. That can't change.`)
      : make("div", { class: "function-gives" }, ...typeChoices({
        name: "function-gives", itemName: "function-gives-item", legend: "Gives back", picked: gives, nothing: true,
        onpick(type) {
          gives = type;
        },
      }));
    return make(
      "form",
      {
        onsubmit(event) {
          event.preventDefault();
          const words = name.value.trim();
          const names = inputs.map((input) => input.box.value.trim());
          const twice = names.find((one, at) => names.findIndex((other) => other.toLowerCase() === one.toLowerCase()) !== at);
          if (!words) problem.textContent = "Type a name for the function first.";
          else if (others.some((other) => other.name.toLowerCase() === words.toLowerCase())) {
            problem.textContent = `You already have a function called ${words}. Try another name.`;
          } else if (names.some((one) => !one)) problem.textContent = "Give every input a name.";
          else if (twice) problem.textContent = `Two inputs are called ${twice}. Give each one its own name.`;
          else {
            close({
              name: words,
              inputs: inputs.map((input, at) => ({
                id: input.id ?? Blockly.utils.idGenerator.genUid(), name: names[at], type: input.type,
              })),
              gives,
            });
          }
        },
      },
      make("label", { for: "function-name" }, "Name"),
      name,
      make("fieldset", { class: "function-inputs-box" },
        make("legend", {}, "Inputs"),
        make("p", { class: "hint" }, "Each input has a name and a type. A function can have none."),
        rows,
        make("div", { class: "row" }, add)),
      givesPart,
      problem,
      make("div", { class: "row" },
        make("button", { class: "z-btn z-stop" }, found ? "Save" : "Make it"),
        button("Cancel", () => close(null))),
    );
  }, { wide: true });
}

/**
 * Makes a new function, and calls `place(found)` to put its function block in the project. Both
 * are one edit, so Undo takes both away.
 */
async function makeFunction(workspace, place) {
  const answer = await askFunction(workspace);
  if (!answer) return;
  const made = { id: Blockly.utils.idGenerator.genUid(), ...answer };
  Blockly.Events.setGroup(true);
  try {
    changeFunctions(workspace, [...functionsIn(workspace), made]);
    place(made);
  } finally {
    Blockly.Events.setGroup(false);
  }
}

/** Changes a function's name and inputs. Blocks that use an input that goes, go with it. */
async function changeFunction(workspace, id) {
  const found = findFunction(workspace, id);
  if (!found) return;
  const answer = await askFunction(workspace, found);
  if (!answer) return;
  const kept = new Set(answer.inputs.map((input) => input.id));
  const gone = found.inputs.filter((input) => !kept.has(input.id));
  const goneIds = new Set(gone.map((input) => input.id));
  const using = workspace.getAllBlocks(false).filter((block) =>
    INPUT_BLOCKS.includes(block.type) && goneIds.has(block.getFieldValue("INPUT")));
  if (using.length > 0) {
    const names = gone.filter((input) => using.some((block) => block.getFieldValue("INPUT") === input.id)).map((input) => input.name);
    const words = `${names.join(" and ")} ${names.length === 1 ? "is" : "are"} used by ${blocksWord(using.length)} inside ${found.name}. ` +
      "Removing it takes those blocks away too.";
    if (!(await confirmWith("Remove an input?", words, "Remove"))) return;
  }
  Blockly.Events.setGroup(true);
  try {
    // A block put in a space that goes is kept, just beside its old place.
    for (const block of workspace.getAllBlocks(false)) {
      if (!CALLS.includes(block.type) || block.getFieldValue("FUNCTION") !== id) continue;
      for (const input of gone) {
        const inside = block.getInputTargetBlock(`IN_${input.id}`);
        if (inside && !inside.isShadow()) {
          inside.unplug();
          inside.moveBy(24, 24);
        }
      }
    }
    for (const block of using) if (!block.isDeadOrDying()) block.dispose(true);
    changeFunctions(workspace, functionsIn(workspace).map((other) => (other.id === id ? { ...other, ...answer, id } : other)));
  } finally {
    Blockly.Events.setGroup(false);
  }
}

/** Deletes a function, with its function block and every block that uses it, after asking. */
async function deleteFunction(define) {
  const workspace = define.workspace;
  const id = define.getFieldValue("FUNCTION");
  const found = findFunction(workspace, id);
  const users = usersOf(define);
  const words = `${found?.name ?? "This function"} is used by ${blocksWord(users.length)}. ` +
    "Deleting it deletes those blocks too. Undo brings them all back.";
  if (users.length > 0 && !(await confirmWith("Delete this function?", words, "Delete all of it"))) return;
  Blockly.Events.setGroup(true);
  try {
    for (const block of users) if (!block.isDeadOrDying()) block.dispose(true);
    define.dispose(false);
    changeFunctions(workspace, functionsIn(workspace).filter((other) => other.id !== id));
  } finally {
    Blockly.Events.setGroup(false);
  }
}

const FUNCTION_BLOCKS = [DEFINE, ...CALLS];

/** Whether saved blocks, as Blockly's JSON, hold a function block or a block that uses one. */
function holdsFunctionBlock(saved) {
  if (saved === null || typeof saved !== "object") return false;
  if (FUNCTION_BLOCKS.includes(saved.type)) return true;
  return Object.values(saved).some(holdsFunctionBlock);
}

/** Whether a change can alter which blocks use a function. Most changes can't. */
function touchesFunctions(workspace, event) {
  const among = (block) =>
    Boolean(block) && block.getDescendants(false).some((inside) => FUNCTION_BLOCKS.includes(inside.type));
  switch (event.type) {
    case Blockly.Events.BLOCK_CREATE:
      return (event.ids ?? []).some((id) => FUNCTION_BLOCKS.includes(workspace.getBlockById(id)?.type));
    case Blockly.Events.BLOCK_DELETE:
      return holdsFunctionBlock(event.oldJson);
    case Blockly.Events.BLOCK_MOVE:
      return among(workspace.getBlockById(event.blockId));
    case Blockly.Events.BLOCK_CHANGE:
      return FUNCTION_BLOCKS.includes(workspace.getBlockById(event.blockId)?.type);
    default:
      return false;
  }
}

/** A function block can't go to the trash while something uses it. */
function followUses(workspace) {
  for (const define of workspace.getTopBlocks(false)) {
    if (define.type === DEFINE) define.setDeletable(usersOf(define).length === 0);
  }
}

/** When a function block that nothing uses is deleted, the function goes with it. */
function forgetDeleted(workspace, event) {
  if (event.type !== Blockly.Events.BLOCK_DELETE || !event.recordUndo || isOpening()) return;
  if (event.oldJson?.type !== DEFINE) return;
  const id = event.oldJson.fields?.FUNCTION;
  if (!findFunction(workspace, id) || definitionOf(workspace, id)) return;
  const used = workspace.getAllBlocks(false).some((block) => CALLS.includes(block.type) && block.getFieldValue("FUNCTION") === id);
  if (used) return;
  Blockly.Events.setGroup(event.group);
  try {
    changeFunctions(workspace, functionsIn(workspace).filter((other) => other.id !== id));
  } finally {
    Blockly.Events.setGroup(false);
  }
}

/**
 * The Functions drawer, made each time it opens: for each function, the block that uses it and
 * the blocks that only work inside it. Its function block is there too while it isn't in the
 * project, such as after its use was copied from another project.
 */
/** What a space of this type starts with in the drawer. A list has no typing box. */
const space = (type) => (SHADOWS[type] ? { shadow: SHADOWS[type] } : {});

function drawer(newFunction) {
  return (workspace) => {
    const items = [newFunction];
    const list = [...functionsIn(workspace)].sort((one, other) => one.name.localeCompare(other.name));
    for (const found of list) {
      const fields = { FUNCTION: found.id };
      items.push({ kind: "label", text: found.name });
      if (!definitionOf(workspace.targetWorkspace ?? workspace, found.id)) items.push({ kind: "block", type: DEFINE, fields });
      const inputs = Object.fromEntries(found.inputs.map((input) => [`IN_${input.id}`, space(input.type)]));
      // A function that gives something back can also be called in a stack, ignoring its answer.
      if (found.gives) items.push({ kind: "block", type: "zonk_call_value", fields, inputs });
      items.push({ kind: "block", type: "zonk_call", fields, inputs });
      items.push({ kind: "label", text: `Inside ${found.name}` });
      for (const input of found.inputs) items.push({ kind: "block", type: "zonk_input", fields: { INPUT: input.id } });
      const [first] = found.inputs;
      if (first) {
        items.push({ kind: "block", type: "zonk_set_input", fields: { INPUT: first.id }, inputs: { VALUE: space(first.type) } });
      }
      const number = found.inputs.find((input) => input.type === NUMBER);
      if (number) {
        items.push({ kind: "block", type: "zonk_change_input", fields: { INPUT: number.id }, inputs: { DELTA: { shadow: { type: "zonk_number", fields: { NUM: 1 } } } } });
      }
      items.push(found.gives
        ? { kind: "block", type: "zonk_return_value", inputs: { VALUE: space(found.gives) } }
        : { kind: "block", type: "zonk_return" });
    }
    return items;
  };
}

/** The functions some saved blocks use or take an input of, to copy along with them. */
function functionsUsedBy(workspace, blocks) {
  const ids = new Set();
  for (const block of blocks) {
    if (CALLS.includes(block.type) || block.type === DEFINE) ids.add(block.getFieldValue("FUNCTION"));
    if (INPUT_BLOCKS.includes(block.type)) ids.add(inputOf(workspace, block.getFieldValue("INPUT"))?.owner.id);
  }
  return functionsIn(workspace).filter((found) => ids.has(found.id));
}

/** Adds copied functions that a project doesn't have yet. A name already taken gets a number. */
function addFunctions(workspace, copied) {
  const have = functionsIn(workspace);
  const ids = new Set(have.map((found) => found.id));
  const extra = (copied ?? []).filter((found) => found && !ids.has(found.id));
  if (extra.length === 0) return;
  const names = new Set(have.map((found) => found.name.toLowerCase()));
  const added = extra.map((found) => {
    let name = found.name;
    for (let number = 2; names.has(name.toLowerCase()); number += 1) name = `${found.name}${number}`;
    names.add(name.toLowerCase());
    return { ...found, name };
  });
  changeFunctions(workspace, [...have, ...added]);
}

/**
 * Makes the Functions drawer one that is drawn each time it opens. Call it before Blockly starts,
 * and give what it returns to `useFunctions`.
 */
export function functionsDrawer(toolbox) {
  const drawerItem = toolbox.contents.find((item) => item.toolboxitemid === "drawer-functions");
  const newFunction = drawerItem?.contents?.find((item) => item.kind === "button");
  if (drawerItem) {
    drawerItem.custom = "ZONK_FUNCTIONS";
    delete drawerItem.contents;
  }
  return drawer(newFunction);
}

/** The block areas that have functions. */
const withFunctions = new WeakSet();

// A function block's menu items belong to the whole page, so they are added once, when this
// script loads. Each works on the block area of the block it was used on.
{
  const registry = Blockly.ContextMenuRegistry.registry;
  const changes = (block) =>
    block?.type === DEFINE && !block.isInFlyout && withFunctions.has(block.workspace) &&
    !block.workspace.isReadOnly();
  registry.register({
    id: "zonkChangeFunction",
    scopeType: Blockly.ContextMenuRegistry.ScopeType.BLOCK,
    weight: -2,
    displayText: "Change name or inputs",
    preconditionFn: ({ block }) => (changes(block) ? "enabled" : "hidden"),
    callback: ({ block }) => changeFunction(block.workspace, block.getFieldValue("FUNCTION")),
  });
  registry.register({
    id: "zonkDeleteFunction",
    scopeType: Blockly.ContextMenuRegistry.ScopeType.BLOCK,
    weight: 5,
    displayText: "Delete function",
    // Unused, it can go like any block, with Blockly's own Delete.
    preconditionFn: ({ block }) => (changes(block) && !block.isDeletable() ? "enabled" : "hidden"),
    callback: ({ block }) => deleteFunction(block),
  });
}

/**
 * Sets up functions in the block area. `place(found)` puts a new function's function block where
 * the student can see it.
 */
export function useFunctions(workspace, drawn, { place }) {
  workspace.registerToolboxCategoryCallback("ZONK_FUNCTIONS", drawn);
  workspace.registerButtonCallback("zonk_new_function", () => makeFunction(workspace, place));
  withFunctions.add(workspace);
  workspace.addChangeListener((event) => {
    if (event.isUiEvent) return;
    forgetDeleted(workspace, event);
    // Looking through every block for each function is only worth it when the answer can change.
    if (touchesFunctions(workspace, event)) followUses(workspace);
  });
}
