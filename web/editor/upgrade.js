// Projects saved before Zonk had types still open. Before Blockly sees one, its variables become
// numbers, and a block that doesn't fit its space any more is moved out beside it with a note.
// A "when" block's limit past the range of its unit moves inside. Nothing else changes.

import { everyBlock } from "./opening.js";
import { BOOLEAN, NUMBER, SHADOWS, STRING, inOrder, nameOf, namesOf } from "./type-list.js";

/** What the note on a moved block says. */
export function noteFor(needs, found) {
  const space = needs === null
    ? "the other side of that comparison is a different type"
    : `that space needs ${namesOf(needs)}`;
  return `I moved this block here because it gives a ${nameOf(found)}, and ${space}. ` +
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
    if (!variable.type) variable.type = NUMBER;
    variables.set(variable.id, variable.type);
  }
  const known = new Map(definitions.map((definition) => [definition.type, definition]));
  const variableType = (block) => variables.get(block.fields?.VAR?.id) ?? NUMBER;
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

  const misfits = [];
  const shadowsToMatch = [];
  const tops = new Map();
  everyBlock(project, (block, place, parent) => {
    // A copied block carries its variable along, with the type it had.
    for (const value of Object.values(block.fields ?? {})) {
      if (value && typeof value === "object" && "type" in value && !value.type) value.type = NUMBER;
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
        if (one.real && one.type === BOOLEAN) {
          misfits.push({ parent: block, place: one.name, block: one.slot.block, needs: [NUMBER, STRING], found: BOOLEAN });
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

  // A "when" block's limit saved before the page kept it inside its unit's range, such as 300
  // inches on a sensor that reads to about 137.8, moves to the nearest end, which is what runs.
  // Its block would move it as it opens, and the project would look damaged.
  everyBlock(project, (block) => {
    const limits = known.get(block.type)?.zonk_limits;
    const range = limits?.ranges[block.fields?.[limits.field]];
    const limit = block.fields?.LIMIT;
    if (range && typeof limit === "number") {
      block.fields.LIMIT = Math.min(Math.max(limit, range.min), range.max);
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
