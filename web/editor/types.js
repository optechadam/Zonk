// Types: every value is a number, a string or a boolean, and each has its own block shape. A block
// of the wrong type doesn't snap in, and the editor says why.

import { button, dialog, make } from "./page.js";

const Blockly = globalThis.Blockly;

/** The three types, as Blockly names them, as students see them, and short names for variables. */
export const TYPES = [
  { type: "Number", name: "number", short: "num", example: "Any number, such as 7 or -2.5." },
  { type: "String", name: "string", short: "str", example: "Text: letters, digits, spaces and symbols in a row, such as \"hello\"." },
  { type: "Boolean", name: "boolean", short: "bool", example: "True or false." },
];
const nameOf = (type) => TYPES.find((found) => found.type === type)?.name ?? "number";

/** What an empty space of each type holds, so it can be typed in. */
export const SHADOWS = {
  Number: { type: "zonk_number", fields: { NUM: 0 } },
  String: { type: "zonk_text", fields: { TEXT: "" } },
  Boolean: { type: "zonk_boolean", fields: { BOOL: "true" } },
};
const SHADOW_TYPES = { zonk_number: "Number", zonk_text: "String", zonk_boolean: "Boolean" };
/** Only = and ≠ take booleans. The others put two values in order. */
const inOrder = (op) => op !== "equal" && op !== "not_equal";

/** Registers something with Blockly once, even if this file is run again. */
function once(type, name, register) {
  if (!Blockly.registry.hasItem(type, name)) register();
}

/** A variable's type. Variables saved before types are numbers. */
export const typeOfVariable = (variable) => variable?.getType() || "Number";

/** The type a block gives, or `null` if it could be anything. */
const typeOfBlock = (block) => block?.outputConnection?.getCheck()?.[0] ?? null;

/** While a project opens, its blocks are shown as saved, and nothing is changed to fit. */
let opening = false;
export function whileOpening(on) {
  opening = on;
}
export const isOpening = () => opening;

/**
 * Zelos draws strings round, like numbers. Here they get square ends, so each type has its own
 * shape: round numbers, square strings and six-sided booleans.
 */
class Constants extends Blockly.zelos.ConstantProvider {
  shapeFor(connection) {
    const { INPUT_VALUE, OUTPUT_VALUE } = Blockly.ConnectionType;
    if (connection.type === INPUT_VALUE || connection.type === OUTPUT_VALUE) {
      const checks = connection.getCheck() ?? connection.targetConnection?.getCheck();
      if (checks?.length === 1 && checks[0] === "String") return this.SQUARED;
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

/** A variable, which tells its block when it changes so the block can take its shape. */
class FieldTypedVariable extends Blockly.FieldVariable {
  doValueUpdate_(id) {
    super.doValueUpdate_(id);
    this.getSourceBlock()?.zonkFollowType?.();
  }
}
once(Blockly.registry.Type.FIELD, "field_zonk_variable", () =>
  Blockly.fieldRegistry.register("field_zonk_variable", FieldTypedVariable));

const extension = (name, add) => {
  if (!Blockly.Extensions.isRegistered(name)) Blockly.Extensions.register(name, add);
};

/** Variable blocks take the shape of their variable's type, and "set" only takes that type. */
extension("zonk_typed_variable", function () {
  this.zonkFollowType = () => {
    const variable = this.getField("VAR")?.getVariable();
    const type = typeOfVariable(variable);
    if (this.outputConnection) this.setOutput(true, type);
    const value = this.getInput("VALUE");
    if (value) {
      if (!opening) matchShadow(value.connection, type);
      value.setCheck(type);
    }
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
    else if (!left && !right) matchShadow(b, SHADOW_TYPES[a.getShadowState(true)?.type] ?? "Number");
  });
});

/** Why a block can't go in a space, in a student's words, or `null` if it can. */
function whyNot(input, output) {
  const parent = input.getSourceBlock();
  const found = typeOfBlock(output.getSourceBlock());
  const needs = input.getCheck();
  if (needs && found && !needs.includes(found)) {
    return `That space needs a ${nameOf(needs[0])}, and this block gives a ${nameOf(found)}.`;
  }
  if (parent.type !== "zonk_compare" || !found) return null;
  if (found === "Boolean" && inOrder(parent.getFieldValue("OP"))) {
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

/** Checks types the way Zonk does, and remembers why a block was refused. */
class Checker extends Blockly.ConnectionChecker {
  doTypeChecks(a, b) {
    const { INPUT_VALUE, OUTPUT_VALUE } = Blockly.ConnectionType;
    const input = a.type === INPUT_VALUE ? a : b.type === INPUT_VALUE ? b : null;
    const output = a.type === OUTPUT_VALUE ? a : b.type === OUTPUT_VALUE ? b : null;
    if (!input || !output) return super.doTypeChecks(a, b);
    const why = whyNot(input, output);
    if (why) {
      refused = { input, output, why };
      return false;
    }
    return super.doTypeChecks(a, b);
  }
}
once(Blockly.registry.Type.CONNECTION_CHECKER, "zonk", () =>
  Blockly.registry.register(Blockly.registry.Type.CONNECTION_CHECKER, "zonk", Checker));

/**
 * Calls `tell(words)` when a block is dropped next to a space it doesn't fit, with the reason.
 * Blockly only refuses to snap it in.
 */
export function explainRefusals(workspace, tell) {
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
  const short = TYPES.find((found) => found.type === type)?.short ?? "num";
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

/** Asks for a new variable's type and name, and makes it. Number is already picked. */
export async function makeVariable(workspace) {
  const taken = variablesOf(workspace).map((variable) => variable.getName());
  const answer = await dialog("New variable", (close) => {
    let type = "Number";
    const input = make("input", { id: "variable-name", maxlength: 40, autofocus: true, autocomplete: "off" });
    input.value = suggestName(type, taken);
    const problem = make("p", { class: "problem", role: "alert" });
    const hint = make("p", { class: "hint", id: "type-hint" }, TYPES[0].example);
    const choices = TYPES.map((found) =>
      make("label", { class: "type-choice" },
        make("input", {
          type: "radio", name: "variable-type", value: found.type, checked: found.type === type,
          "aria-describedby": "type-hint",
          onchange() {
            // A name the student typed stays. One that was only suggested follows the type.
            if (input.value === suggestName(type, taken)) input.value = suggestName(found.type, taken);
            type = found.type;
            hint.textContent = found.example;
          },
        }),
        make("span", {}, found.name)));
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
      make("fieldset", { class: "types" }, make("legend", {}, "Type"), ...choices),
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
      const shadow = SHADOWS[typeOfVariable(first)];
      items.push({ ...using(set, first), inputs: { VALUE: { shadow } } });
    }
    const number = variables.find((variable) => typeOfVariable(variable) === "Number");
    if (number) items.push(using(change, number));
    return items.filter(Boolean);
  };
}
