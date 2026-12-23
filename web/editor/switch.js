// The switch block: it checks a number or a string once, and runs the blocks of the case that
// matches it, or of its default. "+" and "−" add and take off cases and the default.

import { growing } from "./grow.js";
import { isOpening } from "./types.js";

const Blockly = globalThis.Blockly;

export const SWITCH = "zonk_switch";
const STYLE = "control_blocks";
/** The types a switch can check, as Blockly's checks name them. */
const CHECKS = ["Number", "String"];

/** The type of the block in the switch's space, or `null` if it doesn't say. */
function typeInside(block) {
  const check = block.getInputTargetBlock("VALUE")?.outputConnection?.getCheck();
  return check?.length === 1 && CHECKS.includes(check[0]) ? check[0] : null;
}

/** A case's value as the other type: a number as its digits, and digits as their number. */
function converted(value, kind) {
  if (kind === "String") return String(value ?? "");
  const number = Number(String(value ?? "").trim());
  return String(value ?? "").trim() !== "" && Number.isFinite(number) ? number : null;
}

/** A field for a case's value, of the type the switch checks. */
function caseField(kind, value) {
  return kind === "String" ? new Blockly.FieldTextInput(value ?? "") : new Blockly.FieldNumber(value ?? 0);
}

/** The next whole number above every case's value, so a new case doesn't match an old one. */
function nextValue(block) {
  let highest = 0;
  for (let number = 0; number < block.zonkMiddles; number += 1) {
    const value = Number(block.getFieldValue(`CASE${number}`));
    if (Number.isFinite(value)) highest = Math.max(highest, Math.floor(value));
  }
  return highest + 1;
}

/** Which kind of slot each input is, from a list, and each case's blocks a stack. */
const slotsWith = (fixed) => ({
  get: (name) => fixed.get(name) ?? (/^DO\d+$/.test(name) ? "statement" : undefined),
});

const grows = growing({
  least: 1,
  saved: { middles: "cases", end: "default" },
  middle: {
    add(block, number) {
      const value = nextValue(block);
      const start = block.zonkKind === "String" ? String(value) : value;
      block
        .appendDummyInput(`CASE_ROW${number}`)
        .appendField("case")
        .appendField(caseField(block.zonkKind, start), `CASE${number}`);
      block.appendStatementInput(`DO${number}`);
    },
    inputs: (number) => [`CASE_ROW${number}`, `DO${number}`],
  },
  end: {
    add(block) {
      block.appendDummyInput("DEFAULT_ROW").appendField("default");
      block.appendStatementInput("DEFAULT");
    },
    inputs: ["DEFAULT_ROW", "DEFAULT"],
  },
  words: { add: "Add a case, or the default", takeOff: "Take off the last case, or the default" },
});

Blockly.Blocks[SWITCH] = {
  ...grows,
  zonkShape: "statement",
  // For a project with blocks this Pi lacks: which kind of slot each input is.
  zonkSlots: slotsWith(new Map([["VALUE", "value"], ["DEFAULT", "statement"]])),
  init() {
    this.zonkKind = "Number";
    // What each case held before its type changed, so changing back brings it back.
    this.zonkKept = new Map();
    this.appendValueInput("VALUE").setCheck(CHECKS).appendField("switch");
    this.setPreviousStatement(true);
    this.setNextStatement(true);
    this.setStyle(STYLE);
    // Each case starts its own line, under the value it checks.
    this.setInputsInline(false);
    this.setTooltip(
      "Checks this value once, then runs the blocks of the case that matches it. If no case " +
        "matches, it runs the default's blocks. Press + to add a case or the default, and − to " +
        "take the last one off.",
    );
    this.zonkStartGrowing();
    this.setOnChange((event) => this.zonkFollowValue(event));
  },

  saveExtraState() {
    return { ...grows.saveExtraState.call(this), type: this.zonkKind };
  },

  loadExtraState(state) {
    this.zonkSetKind(CHECKS.includes(state?.type) ? state.type : "Number");
    grows.loadExtraState.call(this, state);
  },

  /**
   * Makes each case's field the type the switch checks. A value that fits is kept, such as 3 and
   * "3". Changing back brings back what a case held before, if it wasn't changed in between.
   */
  zonkSetKind(kind) {
    if (kind === this.zonkKind) return;
    this.zonkKind = kind;
    for (let number = 0; number < this.zonkMiddles; number += 1) {
      const name = `CASE${number}`;
      const old = this.getFieldValue(name);
      const memory = this.zonkKept.get(name);
      const unchanged = memory && String(memory.to) === String(old);
      const value = unchanged ? memory.from : (converted(old, kind) ?? (kind === "String" ? "" : 0));
      this.zonkKept.set(name, { from: old, to: value });
      const row = this.getInput(`CASE_ROW${number}`);
      row.removeField(name);
      row.appendField(caseField(kind, value), name);
    }
  },

  /** When a block of the other type goes in the space, the cases change type to match. */
  zonkFollowValue(event) {
    if (isOpening() || this.isInFlyout || this.isDeadOrDying()) return;
    if (event.type !== Blockly.Events.BLOCK_MOVE && event.type !== Blockly.Events.BLOCK_CREATE) return;
    const kind = typeInside(this);
    if (!kind || kind === this.zonkKind) return;
    const before = JSON.stringify(this.saveExtraState());
    const group = Blockly.Events.getGroup();
    if (!group) Blockly.Events.setGroup(event.group || true);
    try {
      this.zonkSetKind(kind);
      const Change = Blockly.Events.get(Blockly.Events.BLOCK_CHANGE);
      Blockly.Events.fire(new Change(this, "mutation", null, before, JSON.stringify(this.saveExtraState())));
    } finally {
      if (!group) Blockly.Events.setGroup(false);
    }
  },
};
