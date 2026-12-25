// The types and what goes with each. Nothing here needs Blockly, so the code that upgrades
// old projects before Blockly sees them uses it too.

/**
 * The three types that aren't lists, as Blockly names them in checks and saved projects. Every
 * other script takes a type's name from here, so each is written once.
 */
export const NUMBER = "Number";
export const STRING = "String";
export const BOOLEAN = "Boolean";

/** The three types, as Blockly names them, as students see them, and short names for variables. */
export const TYPES = [
  { type: NUMBER, name: "number", short: "num", example: "Any number, such as 7 or -2.5." },
  { type: STRING, name: "string", short: "str", example: "Text: letters, digits, spaces and symbols in a row, such as \"hello\"." },
  { type: BOOLEAN, name: "boolean", short: "bool", example: "True or false." },
];

/**
 * The three list types. A list holds items of one type, in order. All three share one block
 * shape, and the words say which it is.
 */
export const LISTS = [
  { type: "ListOfNumber", item: NUMBER, name: "list of numbers", short: "nums", example: "Numbers in order, such as [3, 1, 4]." },
  { type: "ListOfString", item: STRING, name: "list of strings", short: "strs", example: "Strings in order, such as [\"red\", \"green\"]." },
  { type: "ListOfBoolean", item: BOOLEAN, name: "list of booleans", short: "bools", example: "Trues and falses in order, such as [true, false]." },
];

/** Every type a variable, a function's input or a function's answer can have. */
export const EVERY_TYPE = [...TYPES, ...LISTS];

/** Whether a type is one of the list types. */
export const isList = (type) => LISTS.some((found) => found.type === type);

/** The type of a list's items, or `null` for a type that isn't a list. */
export const itemOf = (type) => LISTS.find((found) => found.type === type)?.item ?? null;

/** The type of a list of these items. */
export const listOf = (item) => LISTS.find((found) => found.item === item)?.type ?? null;

/** A type as students see it, such as "number" or "list of numbers". */
export const nameOf = (type) => EVERY_TYPE.find((found) => found.type === type)?.name ?? "number";

/** The types a space takes, as students see them: "a number or a string", or "a list" for any list. */
export function namesOf(types) {
  if (types.length === LISTS.length && types.every(isList)) return "a list";
  return types.map((type) => `a ${nameOf(type)}`).join(" or ");
}

/** What an empty space of each type holds, so it can be typed in. */
export const SHADOWS = {
  [NUMBER]: { type: "zonk_number", fields: { NUM: 0 } },
  [STRING]: { type: "zonk_text", fields: { TEXT: "" } },
  [BOOLEAN]: { type: "zonk_boolean", fields: { BOOL: "true" } },
};

/** Only = and ≠ take booleans. The others put two values in order. */
export const inOrder = (op) => op !== "equal" && op !== "not_equal";
