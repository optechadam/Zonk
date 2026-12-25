// Types: every value is a number, a string, a boolean or a list of one of those, and each has its
// own block shape. A block of the wrong type doesn't snap in, and the editor says why.

import { button, dialog, make } from "./page.js";
import { BOOLEAN, EVERY_TYPE, LISTS, NUMBER, SHADOWS, STRING, TYPES, inOrder, isList, nameOf, namesOf } from "./type-list.js";

const Blockly = globalThis.Blockly;

const SHADOW_TYPES = { zonk_number: NUMBER, zonk_text: STRING, zonk_boolean: BOOLEAN };

/** Registers something with Blockly once, even if this file is run again. */
function once(type, name, register) {
  if (!Blockly.registry.hasItem(type, name)) register();
}

/** A variable's type. Variables saved before types are numbers. */
export const typeOfVariable = (variable) => variable?.getType() || NUMBER;

/** The type a block gives, or `null` if it could be anything. */
export const typeOfBlock = (block) => block?.outputConnection?.getCheck()?.[0] ?? null;

/** While a project opens, its blocks are shown as saved, and nothing is changed to fit. */
let opening = false;
export function whileOpening(on) {
  opening = on;
}
export const isOpening = () => opening;

/** How far a list's corners are cut, in the renderer's grid units. */
const LIST_CUT = 2;

/**
 * Zelos draws strings round, like numbers. Here they get square ends, so each type has its own
 * shape: round numbers, square strings and six-sided booleans. A list of any item type is a box
 * with its corners cut off, a shape Zelos doesn't have.
 */
class Constants extends Blockly.zelos.ConstantProvider {
  constructor() {
    super();
    const { SQUARE } = this.SHAPES;
    this.SHAPES = { ...this.SHAPES, LIST: Math.max(...Object.values(this.SHAPES)) + 1 };
    // A list sits in other shapes, and holds them, with the room a square does.
    const padding = Object.fromEntries(
      Object.entries(this.SHAPE_IN_SHAPE_PADDING).map(([outer, inner]) =>
        [outer, { ...inner, [this.SHAPES.LIST]: inner[SQUARE] }]));
    padding[this.SHAPES.LIST] = { ...padding[SQUARE] };
    this.SHAPE_IN_SHAPE_PADDING = padding;
  }

  init() {
    super.init();
    this.LIST = this.makeList();
  }

  /** A box with its four corners cut off straight. */
  makeList() {
    const { lineTo, lineOnAxis } = Blockly.utils.svgPaths;
    const most = LIST_CUT * this.GRID_UNIT;
    const cut = (height) => Math.min(most, height / 4);
    const side = (height, up, right) => {
      const [across, along] = [right ? 1 : -1, up ? -1 : 1];
      const size = cut(height);
      return lineTo(across * size, along * size) +
        lineOnAxis("v", along * (height - size * 2)) +
        lineTo(-across * size, along * size);
    };
    return {
      type: this.SHAPES.LIST,
      isDynamic: true,
      width: (height) => cut(height),
      height: (height) => height,
      connectionOffsetY: (height) => height / 2,
      connectionOffsetX: (width) => -width,
      pathDown: (height) => side(height, false, false),
      pathUp: (height) => side(height, true, false),
      pathRightDown: (height) => side(height, false, true),
      pathRightUp: (height) => side(height, false, true),
    };
  }

  /** The shape of a type, as this renderer draws it. */
  shapeOfType(type) {
    if (isList(type)) return this.LIST;
    return { Boolean: this.HEXAGONAL, String: this.SQUARED }[type] ?? this.ROUNDED;
  }

  shapeFor(connection) {
    const { INPUT_VALUE, OUTPUT_VALUE } = Blockly.ConnectionType;
    if (connection.type === INPUT_VALUE || connection.type === OUTPUT_VALUE) {
      const checks = connection.getCheck() ?? connection.targetConnection?.getCheck();
      if (checks?.length === 1 && checks[0] === STRING) return this.SQUARED;
      // A space for a list of any item type lists all three.
      if (checks?.length && checks.every(isList)) return this.LIST;
      // Six sides mean a boolean and nothing else. Zelos draws them for any space that takes a
      // boolean among other types, such as the first space of "for" before it has a list, so a
      // space that takes more than one type is round here.
      if (checks?.length > 1) return this.ROUNDED;
    }
    return super.shapeFor(connection);
  }
}

class Renderer extends Blockly.zelos.Renderer {
  makeConstants_() {
    return new Constants();
  }
}
once(Blockly.registry.Type.RENDERER, "zonk", () => Blockly.blockRendering.register("zonk", Renderer));

/** Puts an empty space's typing box back with the right type, if it has one of another type. */
export function matchShadow(connection, type) {
  const shadow = connection?.getShadowState(true);
  if (shadow && SHADOW_TYPES[shadow.type] !== type) connection.setShadowState(SHADOWS[type] ?? null);
}

/**
 * Makes a space take one type, or any type for `null`, and gives it a typing box of that type in
 * place of one of another type. With `fillEmpty`, a space with no typing box gets one too. The
 * old box comes out first and the new one goes in last: Blockly refuses a box of the old type in
 * a space for the new one, and the new box in a space that still takes the old type. While a
 * project opens, its boxes stay as saved. A space for a list has no typing box.
 */
export function retypeSpace(input, type, { fillEmpty = false } = {}) {
  const connection = input.connection;
  const shadow = connection.getShadowState(true);
  const wanted = opening || !type ? null : SHADOWS[type];
  // A list has no typing box, so a box of another type only comes out.
  const stale = !opening && Boolean(type) && Boolean(shadow) && SHADOW_TYPES[shadow.type] !== type;
  const inside = connection.targetBlock();
  const found = inside && !inside.isShadow() ? typeOfBlock(inside) : null;
  if (stale) connection.setShadowState(null);
  input.setCheck(type);
  if (wanted && (stale || (!shadow && fillEmpty))) connection.setShadowState(wanted);
  // Blockly pushes out a block that no longer fits. The student is told why.
  if (!opening && type && found && found !== type && connection.targetBlock() !== inside) {
    sayMovedOut(type, found);
  }
}

/** A variable, which tells its block when it changes so the block can take its shape. */
export class FieldTypedVariable extends Blockly.FieldVariable {
  doValueUpdate_(id) {
    super.doValueUpdate_(id);
    this.getSourceBlock()?.zonkFollowType?.();
  }
}
once(Blockly.registry.Type.FIELD, "field_zonk_variable", () =>
  Blockly.fieldRegistry.register("field_zonk_variable", FieldTypedVariable));

export const extension = (name, add) => {
  if (!Blockly.Extensions.isRegistered(name)) Blockly.Extensions.register(name, add);
};

/** Variable blocks take the shape of their variable's type, and "set" only takes that type. */
extension("zonk_typed_variable", function () {
  this.zonkFollowType = () => {
    const variable = this.getField("VAR")?.getVariable();
    const type = typeOfVariable(variable);
    if (this.outputConnection) this.setOutput(true, type);
    const value = this.getInput("VALUE");
    // A list's space has no typing box. Going back to another type, an empty space gets one.
    const wasList = Boolean(value?.connection.getCheck()?.every(isList)) && !value.connection.targetBlock();
    if (value) retypeSpace(value, type, { fillEmpty: wasList });
  };
  this.setTooltip(() => {
    const variable = this.getField("VAR")?.getVariable();
    if (!variable) return "";
    const what = `${variable.getName()} is a ${nameOf(typeOfVariable(variable))} variable.`;
    return this.outputConnection ? what : `${what} Put a ${nameOf(typeOfVariable(variable))} in it.`;
  });
});

/** The two sides of a comparison: their real blocks, or `null`. */
function sides(block) {
  return ["A", "B"].map((name) => {
    const inside = block.getInputTargetBlock(name);
    return inside && !inside.isShadow() ? inside : null;
  });
}

/**
 * Both sides of a comparison have the same type. When one side gets a block, the other side's
 * typing box changes to that type, so "answer = ..." is ready for a string.
 */
extension("zonk_same_type", function () {
  this.setOnChange((event) => {
    if (opening || this.isInFlyout || this.isDeadOrDying()) return;
    if (event.type !== Blockly.Events.BLOCK_MOVE && event.type !== Blockly.Events.BLOCK_CREATE) return;
    const [left, right] = sides(this);
    const a = this.getInput("A").connection;
    const b = this.getInput("B").connection;
    if (left && !right) matchShadow(b, typeOfBlock(left));
    else if (right && !left) matchShadow(a, typeOfBlock(right));
    else if (!left && !right) matchShadow(b, SHADOW_TYPES[a.getShadowState(true)?.type] ?? NUMBER);
  });
});

/**
 * The spaces that take only a variable's block, because their block sets that variable. Each has
 * a way to ask which type the variable must have now, or `null` for any.
 */
const variableSpaces = new WeakMap();

/** Makes a space take only a variable's block, of the type `wanted()` gives when it gives one. */
export function onlyVariables(input, wanted) {
  variableSpaces.set(input.connection, wanted);
}

/** Tells the student something about types, the way a refused block is explained. */
export function tellStudent(words) {
  say?.(words);
}

/** Tells the student a block was moved out of a space, because the space needs another type. */
export function sayMovedOut(type, found) {
  say?.(`That space now needs a ${nameOf(type)}, so I moved the ${nameOf(found)} block out of it.`);
}

/** Why a block can't go in a space, in a student's words, or `null` if it can. */
function whyNot(input, output) {
  const parent = input.getSourceBlock();
  const found = typeOfBlock(output.getSourceBlock());
  const needs = input.getCheck();
  const wanted = variableSpaces.get(input);
  if (wanted) {
    if (output.getSourceBlock().type !== "variables_get") {
      return "That space takes a variable. Drop a variable's block in it, from the Variables drawer.";
    }
    // A list's items are never lists, so a list variable never fits.
    if (isList(found)) {
      return `That space needs a variable that isn't a list, and this one is a ${nameOf(found)}.`;
    }
    const type = wanted();
    // Undo puts a variable back before the list that moved it out is gone, so it is let in.
    if (type && found && found !== type && Blockly.Events.getRecordUndo()) {
      return `That space needs a ${nameOf(type)} variable, and this one is a ${nameOf(found)}.`;
    }
    // The space's own check only gives it its shape, so it isn't asked.
    return null;
  }
  if (needs && found && !needs.includes(found)) {
    return `That space needs ${namesOf(needs)}, and this block gives a ${nameOf(found)}.`;
  }
  if (parent.type !== "zonk_compare" || !found) return null;
  if (found === BOOLEAN && inOrder(parent.getFieldValue("OP"))) {
    return "<, ≤, ≥ and > only put numbers or strings in order. Use = or ≠ to compare booleans.";
  }
  const other = parent.inputList.find((slot) => slot.connection && slot.connection !== input)?.connection;
  const otherType = typeOfBlock(other?.targetBlock()?.isShadow() ? null : other?.targetBlock());
  if (otherType && otherType !== found) {
    return `Both sides need the same type. The other side is a ${nameOf(otherType)}, and this block gives a ${nameOf(found)}.`;
  }
  return null;
}

/** The last space a dragged block was refused from, and why. */
let refused = null;

/** Tells the student something about types, once the editor has said how. */
let say = null;

/** Checks types the way Zonk does, and remembers why a block was refused. */
class Checker extends Blockly.ConnectionChecker {
  doTypeChecks(a, b) {
    const { INPUT_VALUE, OUTPUT_VALUE } = Blockly.ConnectionType;
    const input = a.type === INPUT_VALUE ? a : b.type === INPUT_VALUE ? b : null;
    const output = a.type === OUTPUT_VALUE ? a : b.type === OUTPUT_VALUE ? b : null;
    if (!input || !output) return super.doTypeChecks(a, b);
    const why = whyNot(input, output);
    if (why) {
      // A block can be near two spaces that refuse it, as in "for". The closer one is kept.
      const closer = refused?.output !== output ||
        output.distanceFrom(input) <= output.distanceFrom(refused.input);
      if (closer) refused = { input, output, why };
      return false;
    }
    return variableSpaces.has(input) || super.doTypeChecks(a, b);
  }
}
once(Blockly.registry.Type.CONNECTION_CHECKER, "zonk", () =>
  Blockly.registry.register(Blockly.registry.Type.CONNECTION_CHECKER, "zonk", Checker));

/**
 * Calls `tell(words)` when a block is dropped next to a space it doesn't fit, with the reason.
 * Blockly only refuses to snap it in. A block pushed out of a space that changed type is told
 * the same way.
 */
export function explainRefusals(workspace, tell) {
  say = tell;
  workspace.addChangeListener((event) => {
    if (event.type !== Blockly.Events.BLOCK_DRAG) return;
    if (event.isStart) {
      refused = null;
      return;
    }
    const block = workspace.getBlockById(event.blockId);
    const last = refused;
    refused = null;
    if (!block || !last || block.getParent() || last.output.getSourceBlock() !== block) return;
    const near = last.output.distanceFrom(last.input) <= Blockly.config.snapRadius * 2;
    if (near) tell(last.why);
  });
}

/** The name a new variable of this type starts with: num, then num2, num3 and so on. */
export function suggestName(type, taken) {
  const short = EVERY_TYPE.find((found) => found.type === type)?.short ?? "num";
  const used = new Set(taken.map((name) => name.toLowerCase()));
  if (!used.has(short)) return short;
  let number = 2;
  while (used.has(`${short}${number}`)) number += 1;
  return `${short}${number}`;
}

/** The variables a student made, by name. Messages are kept as variables too, and are left out. */
export function variablesOf(workspace) {
  return workspace
    .getVariableMap()
    .getAllVariables()
    .filter((variable) => variable.getType() !== "message")
    .sort((one, other) => one.getName().localeCompare(other.getName()));
}

/** What the choice of a list is called in a window that asks for a type. It isn't a type by itself. */
const A_LIST = "List";

/**
 * The choices of a type, for a window: number, string, boolean and "list". "list" is one choice,
 * and picking it opens a second row that asks what the list holds, with numbers picked. Returns
 * the two rows. `name` and `itemName` name the two sets of choices, `picked` is the type that
 * starts picked, `nothing` adds the choice of no type, which is `null`, and `onpick` hears each
 * type that is picked.
 */
export function typeChoices({ name, itemName, legend, unseen = false, picked = NUMBER, nothing = false, describedby = null, onpick }) {
  let holds = isList(picked) ? picked : LISTS[0].type;
  const choice = (group, value, words, checked, onchange) => {
    const radio = make("input", { type: "radio", name: group, value, checked, onchange });
    if (describedby) radio.setAttribute("aria-describedby", describedby);
    return make("label", { class: "type-choice" }, radio, make("span", {}, words));
  };
  const items = make("fieldset", { class: "types list-items", hidden: !isList(picked) },
    make("legend", {}, "A list of"),
    ...LISTS.map((list) =>
      choice(itemName, list.type, `${nameOf(list.item)}s`, list.type === holds, () => {
        holds = list.type;
        onpick(holds);
      })));
  const pick = (aList, next) => () => {
    items.hidden = !aList;
    onpick(next());
  };
  const types = make("fieldset", { class: "types" },
    make("legend", unseen ? { class: "z-unseen" } : {}, legend),
    ...(nothing ? [choice(name, "nothing", "nothing", picked === null, pick(false, () => null))] : []),
    ...TYPES.map((found) => choice(name, found.type, found.name, found.type === picked, pick(false, () => found.type))),
    choice(name, A_LIST, "list", isList(picked), pick(true, () => holds)));
  return [types, items];
}

/**
 * Asks for a new variable's type and name, and makes it. Number is already picked. "list" is one
 * choice: picking it opens a second row that asks what the list holds, with numbers picked.
 */
export async function makeVariable(workspace) {
  const taken = variablesOf(workspace).map((variable) => variable.getName());
  const answer = await dialog("New variable", (close) => {
    let type = NUMBER;
    const input = make("input", { id: "variable-name", maxlength: 40, autofocus: true, autocomplete: "off" });
    input.value = suggestName(type, taken);
    const problem = make("p", { class: "problem", role: "alert" });
    const hint = make("p", { class: "hint", id: "type-hint" }, EVERY_TYPE[0].example);
    const become = (next) => {
      // A name the student typed stays. One that was only suggested follows the type.
      if (input.value === suggestName(type, taken)) input.value = suggestName(next, taken);
      type = next;
      hint.textContent = EVERY_TYPE.find((found) => found.type === next).example;
    };
    const [types, items] = typeChoices({
      name: "variable-type", itemName: "list-item", legend: "Type", picked: type, describedby: "type-hint", onpick: become,
    });
    items.id = "list-items";
    return make(
      "form",
      {
        onsubmit(event) {
          event.preventDefault();
          const name = input.value.trim();
          if (!name) problem.textContent = "Type a name first.";
          else if (taken.some((other) => other.toLowerCase() === name.toLowerCase())) {
            problem.textContent = `You already have a variable called ${name}. Try another name.`;
          } else close({ name, type });
        },
      },
      types,
      items,
      hint,
      make("label", { for: "variable-name" }, "Name"),
      input,
      problem,
      make("div", { class: "row" },
        make("button", { class: "z-btn z-stop" }, "Make it"),
        button("Cancel", () => close(null))),
    );
  });
  if (!answer) return null;
  return workspace.getVariableMap().createVariable(answer.name, answer.type);
}

/**
 * The Variables drawer, made each time it opens: a block for each variable, in its type's shape,
 * then "set" and "change" for the first one that fits. `templates` are the blocks the Pi offers.
 */
export function variablesDrawer(templates) {
  const find = (type) => templates.find((item) => item.type === type);
  const [newVariable, get, set, change, print, log] = [
    templates.find((item) => item.kind === "button"),
    find("variables_get"),
    find("variables_set"),
    find("math_change"),
    find("zonk_print"),
    find("zonk_log"),
  ];
  return (workspace) => {
    const variables = variablesOf(workspace);
    const using = (template, variable) => ({ ...template, fields: { VAR: { id: variable.getId() } } });
    // Print and log go first, so they are never pushed out of sight by a long list of variables.
    const items = [newVariable, { kind: "label", text: "Print and log" }, print, log];
    const first = variables[0];
    if (first) {
      items.push({ kind: "label", text: "Your variables" });
      items.push(...variables.map((variable) => using(get, variable)));
      // A space for a list starts empty: a list has no typing box.
      const shadow = SHADOWS[typeOfVariable(first)];
      items.push({ ...using(set, first), inputs: shadow ? { VALUE: { shadow } } : {} });
    }
    const number = variables.find((variable) => typeOfVariable(variable) === NUMBER);
    if (number) items.push(using(change, number));
    return items.filter(Boolean);
  };
}
