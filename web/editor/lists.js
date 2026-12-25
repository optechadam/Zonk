// Lists and the "for" loop. A list holds items of one type, in order, and positions count from 0.
// The list block has a menu for what it holds, and it grows: "+" adds a space for an item and "−" takes the last one off. With no
// spaces it is the empty list. "numbers from … to …" gives the numbers to count through, and
// "+ by" adds the step. A space for an item takes the type of the list beside it.

import { growing } from "./grow.js";
import { LISTS, NUMBER, SHADOWS, STRING, TYPES, isList, itemOf, listOf, nameOf, namesOf } from "./type-list.js";
import {
  extension, isOpening, onlyVariables, retypeSpace, sayMovedOut, tellStudent, typeOfBlock,
  typeOfVariable, variablesOf,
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
const NUMBERS_ONLY = [listOf(NUMBER)];
const SORTABLE = [listOf(NUMBER), listOf(STRING)];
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
 * What a list block holds: numbers, strings or booleans, picked from a menu on the block. The
 * block takes its shape, and each space its type, when this is set.
 */
class FieldItemType extends Blockly.FieldDropdown {
  constructor() {
    super(TYPES.map((found) => [`${found.name}s`, found.type]));
  }

  /** What follows from a pick belongs to it, so one undo takes it all back. */
  setValue(value, fireChangeEvent) {
    const group = Blockly.Events.getGroup();
    if (!group) Blockly.Events.setGroup(true);
    try {
      super.setValue(value, fireChangeEvent);
    } finally {
      if (!group) Blockly.Events.setGroup(false);
    }
  }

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
      .appendField(new Blockly.FieldLabel("list of"), "WORDS")
      .appendField(new FieldItemType(), "TYPE");
    // It fits anywhere until its type is read, as a variable's block does.
    this.setOutput(true, null);
    this.setStyle(STYLE);
    this.setInputsInline(true);
    this.setTooltip(() => {
      const items = nameOf(this.getFieldValue("TYPE"));
      return `A list of ${items}s, in order. Pick what it holds from the menu. Press + to add a space ` +
        "for one more, and − to take the last one off. With no spaces it is the empty list.";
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
    const around = this.outputConnection?.targetConnection;
    this.setOutput(true, listOf(type));
    // What was typed for the type it held is kept, so going back to that type, by the menu or
    // by undo, brings it back.
    const spaces = Array.from({ length: this.zonkMiddles }, (_, number) => this.getInput(item(number)));
    const held = this.zonkHeld;
    this.zonkTyped ??= {};
    if (held && held !== type) {
      this.zonkTyped[held] = spaces.map((space) => space.connection.getShadowState(true));
    }
    this.zonkHeld = type;
    // Each space keeps a typing box, also one that a block of the old type is moved out of.
    let emptied = false;
    for (const [number, space] of spaces.entries()) {
      const inside = realIn(this, space.name);
      retypeSpace(space, type, { fillEmpty: true });
      emptied ||= Boolean(inside) && realIn(this, space.name) !== inside;
      const typed = held === type ? null : this.zonkTyped[type]?.[number];
      if (typed && !isOpening()) space.connection.setShadowState(typed);
    }
    // Blockly moves the list out of a space it no longer fits. One message says all that moved.
    if (around && !this.outputConnection.targetConnection && !isOpening()) {
      const also = emptied ? ` I also moved out what was in it that isn't a ${nameOf(type)}.` : "";
      tellStudent(`This is now a ${nameOf(listOf(type))}, so I moved it out of a space that needs ` +
        `${namesOf(around.getCheck() ?? [])}.${also}`);
    }
    this.zonkSayWhat();
  },

  /** Its words say that it is empty when it is. The menu beside them says what it holds. */
  zonkSayWhat() {
    this.getField("WORDS")?.setValue(this.zonkMiddles ? "list of" : "empty list of");
  },
};

const numbersGrow = growing({
  saved: { end: "by" },
  end: {
    add(block) {
      const space = block.appendValueInput("BY").setCheck(NUMBER).appendField("by");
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
    this.appendValueInput("FROM").setCheck(NUMBER).appendField("numbers from");
    this.appendValueInput("TO").setCheck(NUMBER).appendField("to");
    this.setOutput(true, listOf(NUMBER));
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

/**
 * The "for" loop. Its first space takes a variable's block and nothing else, and its second a
 * list. Once a list is in, the variable has to have the type of the list's items: the space
 * takes that type's shape, only a variable of that type goes in, and one of another type that
 * is in already is moved out.
 */
extension(FOR, function () {
  const space = this.getInput("VAR");
  const wanted = () => itemOf(typeOfBlock(realIn(this, "LIST")));
  onlyVariables(space, wanted);
  const simple = TYPES.map((found) => found.type);
  this.setOnChange((event) => {
    if (this.isDeadOrDying() || this.isInFlyout || event.isUiEvent) return;
    const type = wanted();
    const inside = realIn(this, "VAR");
    const found = typeOfBlock(inside);
    if (type && inside && found !== type) {
      // Undo and a project that opens put back what was there. Only a student's change moves
      // a variable out, and until then the space keeps the shape that goes with it.
      if (isOpening() || !event.recordUndo) return;
      // Moving it out belongs to the change that caused it, so one undo takes both back.
      const group = Blockly.Events.getGroup();
      Blockly.Events.setGroup(event.group);
      try {
        inside.unplug();
        inside.outputConnection.bumpAwayFrom(space.connection, true);
      } finally {
        Blockly.Events.setGroup(group);
      }
      sayMovedOut(type, found);
    }
    // The space takes the shape of the variable that fits: the type of the list's items.
    const check = type ? [type] : simple;
    if (String(space.connection.getCheck()) !== String(check)) space.setCheck(check);
  });
  this.setTooltip(() => {
    const variable = realIn(this, "VAR")?.getField("VAR")?.getVariable();
    const what = "Runs the blocks inside once for each item of the list, in order.";
    return variable
      ? `${what} Each time, ${variable.getName()} is set to that item.`
      : `${what} Drop a variable in the first space and a list in the second.`;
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
