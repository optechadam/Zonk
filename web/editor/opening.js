// Checks a saved project before Blockly sees it. Blockly drops what it doesn't know without saying
// so, and autosave would then save the damage.

/**
 * Calls `visit(block, place, parent, shadow)` for every saved block, a parent before what's inside
 * it. `place` is "top", "next" or an input. A `shadow` is what shows when nothing is plugged in.
 */
export function everyBlock(workspace, visit) {
  // A list instead of recursion, because stacks can be hundreds of blocks deep.
  const waiting = (workspace.blocks?.blocks ?? []).map((block) => ({ block, place: "top", parent: null, shadow: false }));
  while (waiting.length > 0) {
    const found = waiting.pop();
    const { block } = found;
    visit(block, found.place, found.parent, found.shadow);
    for (const [place, slot] of [...Object.entries(block.inputs ?? {}), ["next", block.next]]) {
      if (slot?.block) waiting.push({ block: slot.block, place, parent: block, shadow: false });
      if (slot?.shadow) waiting.push({ block: slot.shadow, place, parent: block, shadow: true });
    }
  }
}

/**
 * Describes placeholders for the blocks that `known` doesn't have, by type. `known` gives a
 * definition's shape: "value", "statement", or nothing.
 */
export function findMissing(workspace, known) {
  const missing = new Map();
  everyBlock(workspace, (block, place, parent) => {
    if (known(block.type)) return;
    const found = missing.get(block.type) ?? { fields: new Set(), inputs: new Map(), value: false };
    missing.set(block.type, found);
    for (const name of Object.keys(block.fields ?? {})) found.fields.add(name);
    for (const [name, slot] of Object.entries(block.inputs ?? {})) {
      const inside = slot.block ?? slot.shadow;
      const shape = inside && (known(inside.type) ?? (inside.next ? "statement" : "value"));
      found.inputs.set(name, shape ?? "value");
    }
    if (place !== "top" && place !== "next") {
      const slot = parent && known(parent.type) ? inputShape(parent.type, place) : null;
      if ((slot ?? "value") === "value" && !block.next) found.value = true;
    }
  });
  return missing;
}

const inputShape = (type, input) => {
  const slots = globalThis.Blockly?.Blocks[type]?.zonkSlots;
  return slots?.get(input) ?? null;
};

/**
 * One line for each block, so two versions of a project can be compared. A shadow goes by its place
 * and not its ID: copying a block copies the IDs of its shadows too, and Blockly changes those when
 * it opens the project.
 */
export function summarize(workspace) {
  const lines = [];
  const names = new Map();
  everyBlock(workspace, (block, place, parent, shadow) => {
    const inside = `${names.get(parent) ?? ""}/${place}`;
    names.set(block, shadow ? `${inside}/shadow` : block.id);
    const fields = Object.entries(block.fields ?? {})
      .map(([name, value]) => `${name}=${JSON.stringify(value?.id ?? value)}`)
      .sort();
    lines.push(`${inside}/${block.type}/${names.get(block)}/${fields}`);
  });
  return lines.sort().join("\n");
}

/** How many blocks the longest stack has. */
export function longestStack(workspace) {
  const lengths = new Map();
  let longest = 0;
  everyBlock(workspace, (block, place, parent) => {
    const length = place === "next" ? (lengths.get(parent) ?? 0) + 1 : 1;
    lengths.set(block, length);
    longest = Math.max(longest, length);
  });
  return longest;
}
