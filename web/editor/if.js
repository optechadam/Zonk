// The "if" block: it checks its condition, then each "else if" in turn, and runs the blocks of the
// first that is true, or of its "else" if none is. "+" adds an "else if" and "−" takes off the
// last one. "+ else" adds the else, and the else's own "−" takes it off.

import { growing } from "./grow.js";
import { BOOLEAN } from "./type-list.js";

const Blockly = globalThis.Blockly;

export const IF = "zonk_if";
const STYLE = "control_blocks";

/** The names of an "else if" part's inputs. The first is 1, since the "if" itself is 0. */
const condition = (number) => `CONDITION${number + 1}`;
const stack = (number) => `DO${number + 1}`;
const then = (number) => `THEN${number + 1}`;

/** Which kind of slot each input is, from a list, and each "else if" a condition and blocks. */
const slotsWith = (fixed) => ({
  get: (name) => fixed.get(name) ??
    (/^CONDITION\d+$/.test(name) ? "value" : /^DO\d+$/.test(name) ? "statement" : undefined),
});

const grows = growing({
  least: 0,
  saved: { middles: "elseIfs", end: "else" },
  middle: {
    add(block, number) {
      block.appendValueInput(condition(number)).setCheck(BOOLEAN).appendField("else if");
      block.appendDummyInput(then(number)).appendField("then");
      block.appendStatementInput(stack(number));
    },
    inputs: (number) => [condition(number), then(number), stack(number)],
  },
  end: {
    add(block) {
      block.appendDummyInput("ELSE_ROW").appendField("else");
      block.appendStatementInput("ELSE");
    },
    inputs: ["ELSE_ROW", "ELSE"],
    label: "else",
  },
  words: {
    add: "Add an else if",
    takeOff: "Take off the last else if",
    addEnd: "Add an else",
    takeOffEnd: "Take off the else",
  },
});

Blockly.Blocks[IF] = {
  ...grows,
  zonkShape: "statement",
  // For a project with blocks this Pi lacks: which kind of slot each input is.
  zonkSlots: slotsWith(new Map([["CONDITION", "value"], ["DO", "statement"], ["ELSE", "statement"]])),
  init() {
    this.appendValueInput("CONDITION").setCheck(BOOLEAN).appendField("if");
    this.appendDummyInput("THEN").appendField("then");
    this.appendStatementInput("DO");
    this.setPreviousStatement(true);
    this.setNextStatement(true);
    this.setStyle(STYLE);
    // "then" goes on the line of its condition, and each part's blocks start a line of their own.
    this.setInputsInline(true);
    this.setTooltip(
      "Runs the blocks inside only if this is true. Press + to add an else if, which checks " +
        "something else, and − to take the last one off. Press + else to add an else, which runs " +
        "when nothing is true.",
    );
    this.zonkStartGrowing();
  },
};
