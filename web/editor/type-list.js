// The three types and what goes with each. Nothing here needs Blockly, so the code that upgrades
// old projects before Blockly sees them uses it too.

/** The three types, as Blockly names them, as students see them, and short names for variables. */
export const TYPES = [
  { type: "Number", name: "number", short: "num", example: "Any number, such as 7 or -2.5." },
  { type: "String", name: "string", short: "str", example: "Text: letters, digits, spaces and symbols in a row, such as \"hello\"." },
  { type: "Boolean", name: "boolean", short: "bool", example: "True or false." },
];

/** A type as students see it, such as "number". */
export const nameOf = (type) => TYPES.find((found) => found.type === type)?.name ?? "number";

/** What an empty space of each type holds, so it can be typed in. */
export const SHADOWS = {
  Number: { type: "zonk_number", fields: { NUM: 0 } },
  String: { type: "zonk_text", fields: { TEXT: "" } },
  Boolean: { type: "zonk_boolean", fields: { BOOL: "true" } },
};

/** Only = and ≠ take booleans. The others put two values in order. */
export const inOrder = (op) => op !== "equal" && op !== "not_equal";
