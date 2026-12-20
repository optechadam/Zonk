// Projects saved before Zonk had types still open. Before Blockly sees one, its variables become
// numbers, and a block that doesn't fit its space any more is moved out beside it with a note.
// A "goes above" or "goes below" block, from before they became one block with a choice, becomes
// that block, and so does "repeat until", from before it could be "repeat while". Nothing else
// changes. The engine on the Pi upgrades those blocks the same way.

import { everyBlock } from "./opening.js";

const NAMES = { Number: "number", String: "string", Boolean: "boolean" };
const SHADOWS = {
  Number: { type: "zonk_number", fields: { NUM: 0 } },
  String: { type: "zonk_text", fields: { TEXT: "" } },
  Boolean: { type: "zonk_boolean", fields: { BOOL: "true" } },
};
/** The ends of the types of blocks Zonk once had, and the choice of the block that took their place. */
const OLDER_LEVEL_EVENTS = [[":when_above", "above"], [":when_below", "below"]];
const LEVEL_EVENT = ":when_level";
/** "repeat until" before it had a choice, and the block with "while" or "until" that took its place. */
const OLDER_REPEAT_UNTIL = "zonk_repeat_until";
const REPEAT_WHILE_UNTIL = "zonk_repeat_while_until";

/** Only = and ≠ take booleans. The others put two values in order. */
const inOrder = (op) => op !== "equal" && op !== "not_equal";

/** What the note on a moved block says. */
export function noteFor(needs, found) {
  const space = needs === null
    ? "the other side of that comparison is a different type"
    : `that space needs ${needs.map((type) => `a ${NAMES[type]}`).join(" or ")}`;
  return `I moved this block here because it gives a ${NAMES[found]}, and ${space}. ` +
    "Put a block of the right type in that space, then delete this note.";
}

/**
 * Upgrades a saved project, given the Pi's block definitions. Returns the upgraded copy, and the
 * blocks that were moved with the ID of the block they came out of.
 */
export function upgrade(saved, definitions) {
  const project = structuredClone(saved ?? {});
  const variables = new Map();
  for (const variable of project.variables ?? []) {
    if (!variable.type) variable.type = "Number";
    variables.set(variable.id, variable.type);
  }
  const known = new Map(definitions.map((definition) => [definition.type, definition]));
  const variableType = (block) => variables.get(block.fields?.VAR?.id) ?? "Number";
  const gives = (block) => {
    if (block.type === "variables_get") return variableType(block);
    return known.get(block.type)?.output ?? null;
  };
  const needs = (parent, input) => {
    if (parent.type === "variables_set" && input === "VALUE") return [variableType(parent)];
    const slot = known.get(parent.type)?.args0?.find((arg) => arg.name === input);
    const check = slot?.check ?? null;
    return check === null ? null : [check].flat();
  };

  everyBlock(project, (block) => {
    if (known.has(block.type)) return;
    if (block.type === OLDER_REPEAT_UNTIL && known.has(REPEAT_WHILE_UNTIL)) {
      block.type = REPEAT_WHILE_UNTIL;
      block.fields = { ...block.fields, MODE: "until" };
      return;
    }
    for (const [ending, compare] of OLDER_LEVEL_EVENTS) {
      if (!block.type?.endsWith(ending)) continue;
      const newer = block.type.slice(0, -ending.length) + LEVEL_EVENT;
      if (!known.get(newer)?.args0?.some((arg) => arg.name === "COMPARE")) continue;
      block.type = newer;
      block.fields = { ...block.fields, COMPARE: compare };
    }
  });

  const misfits = [];
  const shadowsToMatch = [];
  const tops = new Map();
  everyBlock(project, (block, place, parent) => {
    // A copied block carries its variable along, with the type it had.
    for (const value of Object.values(block.fields ?? {})) {
      if (value && typeof value === "object" && "type" in value && !value.type) value.type = "Number";
    }
    tops.set(block, place === "top" ? block : tops.get(parent));
    if (!parent || place === "next" || parent.inputs?.[place]?.block !== block) return;
    const found = gives(block);
    if (found === null) return;
    if (parent.type === "zonk_compare") return;
    const wanted = needs(parent, place);
    if (wanted && !wanted.includes(found)) misfits.push({ parent, place, block, needs: wanted, found });
  });
  everyBlock(project, (block) => {
    if (block.type !== "zonk_compare") return;
    const side = (name) => {
      const slot = block.inputs?.[name];
      const inside = slot?.block ?? slot?.shadow;
      return { name, slot, real: Boolean(slot?.block), type: inside ? gives(inside) : null };
    };
    const [left, right] = [side("A"), side("B")];
    if (inOrder(block.fields?.OP)) {
      for (const one of [left, right]) {
        if (one.real && one.type === "Boolean") {
          misfits.push({ parent: block, place: one.name, block: one.slot.block, needs: ["Number", "String"], found: "Boolean" });
          one.type = null;
        }
      }
    }
    if (!left.type || !right.type || left.type === right.type) return;
    if (right.real) {
      misfits.push({ parent: block, place: "B", block: right.slot.block, needs: null, found: right.type });
    } else if (left.real) {
      shadowsToMatch.push({ slot: right.slot, type: left.type });
    }
  });

  for (const { slot, type } of shadowsToMatch) slot.shadow = structuredClone(SHADOWS[type]);
  const moved = [];
  const perTop = new Map();
  for (const { parent, place, block, needs: wanted, found } of misfits) {
    // An empty space stops the project with a message until it's fixed. A typing box behind the
    // block would let it run with a number nobody chose.
    delete parent.inputs[place];
    const top = tops.get(parent) ?? {};
    const count = perTop.get(top) ?? 0;
    perTop.set(top, count + 1);
    block.x = (top.x ?? 0) + 400;
    block.y = (top.y ?? 0) + 120 * count;
    block.icons = { ...block.icons, comment: { text: noteFor(wanted, found), pinned: true, height: 150, width: 320 } };
    project.blocks ??= { languageVersion: 0, blocks: [] };
    project.blocks.blocks.push(block);
    moved.push({ id: block.id, from: parent.id });
  }
  return { project, moved };
}
