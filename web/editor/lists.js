// Lists and the "for" loop. A list holds items of one type, in order, and positions count from 0.
// The list block grows: "+" adds a space for an item and "−" takes the last one off. With no
// spaces it is the empty list. "numbers from … to …" gives the numbers to count through, and
// "+ by" adds the step. A space for an item takes the type of the list beside it.

import { growing } from "./grow.js";
import { LISTS, SHADOWS, TYPES, isList, itemOf, listOf, nameOf } from "./type-list.js";
import {
  FieldTypedVariable, extension, isOpening, retypeSpace, typeOfBlock, typeOfVariable, variablesOf,
} from "./types.js";

const Blockly = globalThis.Blockly;

const STYLE = "lists_blocks";
export const FOR = "zonk_for";
/** The blocks that change a list, so they name a list variable. */
const CHANGES_A_LIST = [
  "zonk_list_add",
  "zonk_list_replace",
  "zonk_list_delete",
  "zonk_list_clear",
  "zonk_list_remove",
  "zonk_list_insert",
];
/** The blocks that give one item, so they take the type of the list's items. */
const GIVES_AN_ITEM = ["zonk_list_item", "zonk_list_last", "zonk_list_random"];
/** The lists that blocks which don't take every list take, by block type. */
const NUMBERS_ONLY = ["ListOfNumber"];
const SORTABLE = ["ListOfNumber", "ListOfString"];
const TAKES_ONLY = new Map([
  ["zonk_list_sum", NUMBERS_ONLY],
  ["zonk_list_average", NUMBERS_ONLY],
  ["zonk_list_smallest", NUMBERS_ONLY],
  ["zonk_list_largest", NUMBERS_ONLY],
  ["zonk_list_sort", SORTABLE],
]);
/** The spaces of the block that joins two lists. */
const JOINED = ["A", "B"];

/** Registers something with Blockly once, even if this file is run again. */
function once(type, name, register) {
  if (!Blockly.registry.hasItem(type, name)) register();
}

/** The name of a list block's space for item `number`, counting from 0. */
const item = (number) => `ITEM${number}`;

/**
 * The type of a list block's items. It is saved with the block and never shown: the block's
 * words say it. The block takes its shape when this is set.
 */
class FieldItemType extends Blockly.FieldLabelSerializable {
  /** Nothing to read out: the words beside it say what the list holds. */
  getText() {
    return "";
  }

  /** And nothing to draw. */
  initView() {}

  doValueUpdate_(value) {
    super.doValueUpdate_(value);
    this.getSourceBlock()?.zonkFollowType?.();
  }
}

const listGrows = growing({
  saved: { middles: "items" },
  middle: {
    add(block, number) {
      const type = block.getFieldValue("TYPE");
      const space = block.appendValueInput(item(number)).setCheck(type);
      // A project that opens brings its own typing boxes.
      if (!isOpening()) space.connection.setShadowState(SHADOWS[type]);
    },
    inputs: (number) => [item(number)],
  },
  words: { add: "Add an item", takeOff: "Take off the last item" },
});

Blockly.Blocks.zonk_list = {
  ...listGrows,
  zonkShape: "value",
  // For a project with blocks this Pi lacks: which kind of slot each input is.
  zonkSlots: { get: (name) => (/^ITEM\d+$/.test(name) ? "value" : undefined) },
  init() {
    this.appendDummyInput("TOP")
      .appendField(new FieldItemType(TYPES[0].type), "TYPE")
      .appendField(new Blockly.FieldLabel(""), "WORDS");
    this.getField("TYPE").setVisible(false);
    // It fits anywhere until its type is read, as a variable's block does.
    this.setOutput(true, null);
    this.setStyle(STYLE);
    this.setInputsInline(true);
    this.setTooltip(() => {
      const items = nameOf(this.getFieldValue("TYPE"));
      return `A list of ${items}s, in order. Press + to add a space for one more, and − to take the ` +
        "last one off. With no spaces it is the empty list.";
    });
    this.zonkStartGrowing();
  },

  zonkReshape(middles, end) {
    listGrows.zonkReshape.call(this, middles, end);
    this.zonkSayWhat();
  },

  /** Gives the block the shape of a list of its items, and each space the type of an item. */
  zonkFollowType() {
    const type = this.getFieldValue("TYPE");
    if (!listOf(type) || this.zonkMiddles === undefined) return;
    this.setOutput(true, listOf(type));
    for (let number = 0; number < this.zonkMiddles; number += 1) retypeSpace(this.getInput(item(number)), type);
    this.zonkSayWhat();
  },

  /** Its words: what it is a list of, and that it is empty when it is. */
  zonkSayWhat() {
    const name = nameOf(listOf(this.getFieldValue("TYPE")));
    this.getField("WORDS")?.setValue(this.zonkMiddles ? name : `empty ${name}`);
  },
};

const numbersGrow = growing({
  saved: { end: "by" },
  end: {
    add(block) {
      const space = block.appendValueInput("BY").setCheck("Number").appendField("by");
      if (!isOpening()) space.connection.setShadowState({ type: "zonk_number", fields: { NUM: 1 } });
    },
    inputs: ["BY"],
    label: "by",
  },
  words: { addEnd: "Add by, to count in steps", takeOffEnd: "Take off by" },
});

Blockly.Blocks.zonk_numbers = {
  ...numbersGrow,
  zonkShape: "value",
  zonkSlots: new Map([["FROM", "value"], ["TO", "value"], ["BY", "value"]]),
  init() {
    this.appendValueInput("FROM").setCheck("Number").appendField("numbers from");
    this.appendValueInput("TO").setCheck("Number").appendField("to");
    this.setOutput(true, "ListOfNumber");
    this.setStyle(STYLE);
    this.setInputsInline(true);
    this.setTooltip(
      "A list of numbers that counts from the first number to the last, which is included. " +
        "Press + by to count in steps, such as by 2.",
    );
    this.zonkStartGrowing();
  },
};

/** The type of the list a block works on: its list variable's, or that of the block in its list space. */
function listIn(block) {
  const field = block.getField("VAR");
  const type = field ? typeOfVariable(field.getVariable()) : typeOfBlock(realIn(block, "LIST"));
  return isList(type) ? type : null;
}

/** The block a student put in a space, or `null` for a typing box or nothing. */
function realIn(block, name) {
  const inside = block.getInputTargetBlock(name);
  return inside && !inside.isShadow() ? inside : null;
}

/**
 * A block with a list and one of its items: the space for the item takes the type of the list's
 * items, and "item of" gives it. When the list changes, so do they.
 */
extension("zonk_list_items", function () {
  let last;
  this.zonkFollowType = () => {
    const type = itemOf(listIn(this));
    if (type === last) return;
    last = type;
    const space = this.getInput("ITEM");
    if (space) retypeSpace(space, type, { fillEmpty: true });
    if (GIVES_AN_ITEM.includes(this.type)) this.setOutput(true, type);
  };
  followOnChange(this);
});

/** Runs a block's `zonkFollowType` after each change, as part of that change. */
function followOnChange(block) {
  block.setOnChange((event) => {
    if (block.isDeadOrDying() || event.isUiEvent) return;
    // What it does belongs to the change that caused it, so one undo takes both back.
    const group = Blockly.Events.getGroup();
    Blockly.Events.setGroup(event.group);
    try {
      block.zonkFollowType();
    } finally {
      Blockly.Events.setGroup(group);
    }
  });
}

/**
 * The block that joins two lists: it gives the type of the lists in it, and once one space has a
 * list, the other takes only that type.
 */
extension("zonk_list_join", function () {
  const any = LISTS.map((list) => list.type);
  let last;
  this.zonkFollowType = () => {
    const types = JOINED.map((name) => typeOfBlock(realIn(this, name)));
    const type = types.find(isList) ?? null;
    if (type === last) return;
    last = type;
    const check = type ? [type] : any;
    for (const name of JOINED) this.getInput(name)?.setCheck(check);
    this.setOutput(true, check);
  };
  this.zonkFollowType();
  followOnChange(this);
});

/**
 * A block that gives a new list of the type of the list in it. `only` is the list types it takes,
 * or every one if it isn't given.
 */
function sameList(only = LISTS.map((list) => list.type)) {
  return function () {
    this.getInput("LIST")?.setCheck(only);
    let last;
    this.zonkFollowType = () => {
      const type = typeOfBlock(realIn(this, "LIST"));
      const found = isList(type) ? type : null;
      if (found === last) return;
      last = found;
      this.setOutput(true, found ? [found] : only);
    };
    this.zonkFollowType();
    followOnChange(this);
  };
}
extension("zonk_list_same", sameList());
extension("zonk_list_sort", sameList(SORTABLE));

/** The types a "for" block's variable can have: its list's item type, or any that a list holds. */
function fitting(block) {
  const type = itemOf(typeOfBlock(realIn(block, "LIST")));
  return type ? [type] : TYPES.map((found) => found.type);
}

/** The variable of a "for" block. Its menu only offers variables that fit the list in the block. */
class FieldLoopVariable extends FieldTypedVariable {
  constructor(...settings) {
    super(...settings);
    const every = this.menuGenerator_;
    this.menuGenerator_ = function () {
      const block = this.getSourceBlock();
      const options = every.call(this);
      if (!block) return options;
      const fits = fitting(block);
      const variables = block.workspace.getVariableMap();
      return options.filter(([, id]) => {
        const variable = variables.getVariableById(id);
        return !variable || fits.includes(typeOfVariable(variable));
      });
    };
  }
}
once(Blockly.registry.Type.FIELD, "field_zonk_loop_variable", () =>
  Blockly.fieldRegistry.register("field_zonk_loop_variable", FieldLoopVariable));

extension(FOR, function () {
  this.setTooltip(() => {
    const variable = this.getField("VAR")?.getVariable();
    const what = "Runs the blocks inside once for each item of the list, in order.";
    return variable ? `${what} Each time, ${variable.getName()} is set to that item.` : what;
  });
});

/**
 * The Lists drawer, made each time it opens. The blocks that change a list name a list variable,
 * so they are offered once there is one. `templates` are the blocks the Pi offers.
 */
export function listsDrawer(templates) {
  return (workspace) => {
    const lists = variablesOf(workspace).filter((variable) => isList(typeOfVariable(variable)));
    const [first] = lists;
    // A space for an item starts with a typing box for the type of the list's items.
    const using = (template, variable, inputs) => {
      const box = SHADOWS[itemOf(typeOfVariable(variable))];
      const item = template.inputs?.ITEM && box ? { ITEM: { shadow: box } } : {};
      return { ...template.inputs, ...inputs, ...item };
    };
    let told = false;
    return templates.flatMap((template) => {
      if (CHANGES_A_LIST.includes(template.type)) {
        if (first) {
          const fields = { ...template.fields, VAR: { id: first.getId() } };
          return [{ ...template, fields, inputs: using(template, first, {}) }];
        }
        if (told) return [];
        told = true;
        return [
          { kind: "label", text: "To change a list, make a list variable first." },
          { kind: "button", text: "New variable", callbackkey: "zonk_new_variable" },
        ];
      }
      // A block that reads a list starts with a list variable it takes, once there is one.
      if (!template.inputs?.LIST) return [template];
      const only = TAKES_ONLY.get(template.type);
      const fits = lists.find((variable) => !only || only.includes(typeOfVariable(variable)));
      if (!fits) return [template];
      const reading = { block: { type: "variables_get", fields: { VAR: { id: fits.getId() } } } };
      return [{ ...template, inputs: using(template, fits, { LIST: reading }) }];
    });
  };
}

/**
 * The Control drawer, made each time it opens. "for" names a variable, so it is offered once
 * there is one: with a number variable it starts by counting, and with another it waits for a list.
 */
export function controlDrawer(templates) {
  return (workspace) => {
    const simple = variablesOf(workspace).filter((variable) => !isList(typeOfVariable(variable)));
    const counter = simple.find((variable) => typeOfVariable(variable) === "Number");
    const [first] = simple;
    return templates.map((template) => {
      if (template.type !== FOR) return template;
      if (!first) return { kind: "label", text: "To use \"for\", make a variable first." };
      const using = { ...template, fields: { VAR: { id: (counter ?? first).getId() } } };
      // The Pi's block counts. Only a number variable can count.
      return counter ? using : { ...using, inputs: {} };
    });
  };
}
