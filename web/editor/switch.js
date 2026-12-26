// The switch block: it checks a number or a string once, and runs the blocks of the case that
// matches it, or of its default. "+" and "−" add and take off cases. "+ default" adds the default,
// and the default's own "−" takes it off.

import { grownFrom } from "./grow.js";
import { NUMBER, STRING } from "./type-list.js";
import { isOpening } from "./types.js";

const Blockly = globalThis.Blockly;

export const SWITCH = "zonk_switch";

/** A case's value as the other type: a number as its digits, and digits as their number. */
function converted(value, kind) {
  if (kind === STRING) return String(value ?? "");
  const number = Number(String(value ?? "").trim());
  return String(value ?? "").trim() !== "" && Number.isFinite(number) ? number : null;
}

/** How wide a number case's box is at least, for how tall it is. */
const LEAST_WIDTH = 1.4;

/**
 * A number case's box has round ends, like a number block, so it looks different from a string
 * case's square box. Blockly draws every box on a block with small corners.
 */
class RoundNumber extends Blockly.FieldNumber {
  /** At least as wide as a number block's ends need, so a short number is a pill, not an oval. */
  updateSize_(margin) {
    super.updateSize_(margin);
    const least = this.size_.height * LEAST_WIDTH;
    if (this.size_.width >= least) return;
    const padding = margin ?? this.getConstants().FIELD_BORDER_RECT_X_PADDING;
    super.updateSize_(padding + (least - this.size_.width) / 2);
  }

  positionBorderRect_() {
    super.positionBorderRect_();
    const half = `${this.size_.height / 2}`;
    this.borderRect_?.setAttribute("rx", half);
    this.borderRect_?.setAttribute("ry", half);
  }

  /** The box to type in keeps the round ends. */
  widgetCreate_() {
    const input = super.widgetCreate_();
    const box = this.getScaledBBox();
    const half = `${(box.bottom - box.top) / 2}px`;
    input.style.borderRadius = half;
    Blockly.WidgetDiv.getDiv().style.borderRadius = half;
    return input;
  }
}

/** A field for a case's value, of the type the switch checks. */
function caseField(kind, value) {
  return kind === STRING ? new Blockly.FieldTextInput(value ?? "") : new RoundNumber(value ?? 0);
}

/**
 * The switch, from the Pi's description of it. The description names the space for the value it
 * checks and each case's row and box. What is added here is that the cases' boxes are of the type
 * of that value.
 */
export function switchFrom(about) {
  const space = about.first.find((row) => row.kind === "value");
  /** The types a switch can check, as Blockly's checks name them. */
  const checks = space.check;
  const boxed = about.part.find((row) => row.field);
  const partName = (start, number) => `${start}${number + about.countsFrom}`;
  const caseName = (number) => partName(boxed.field, number);
  const rowName = (number) => partName(boxed.name, number);

  /** The type of the block in the switch's space, or `null` if it doesn't say. */
  function typeInside(block) {
    const check = block.getInputTargetBlock(space.name)?.outputConnection?.getCheck();
    return check?.length === 1 && checks.includes(check[0]) ? check[0] : null;
  }

  /** The next whole number above every case's value, so a new case doesn't match an old one. */
  function nextValue(block) {
    let highest = 0;
    for (let number = 0; number < block.zonkMiddles; number += 1) {
      const value = Number(block.getFieldValue(caseName(number)));
      if (Number.isFinite(value)) highest = Math.max(highest, Math.floor(value));
    }
    return highest + 1;
  }

  const grows = grownFrom(about, {
    field(block) {
      const value = nextValue(block);
      return caseField(block.zonkKind, block.zonkKind === STRING ? String(value) : value);
    },
  });

  return {
    ...grows,
    init() {
      this.zonkKind = checks.includes(NUMBER) ? NUMBER : checks[0];
      // What each case held before its type changed, so changing back brings it back.
      this.zonkKept = new Map();
      grows.init.call(this);
      this.setOnChange((event) => this.zonkFollowValue(event));
    },

    saveExtraState() {
      return { ...grows.saveExtraState.call(this), type: this.zonkKind };
    },

    loadExtraState(state) {
      this.zonkSetKind(checks.includes(state?.type) ? state.type : NUMBER);
      grows.loadExtraState.call(this, state);
    },

    /**
     * Makes each case's field the type the switch checks. A value that fits is kept, such as 3
     * and "3". Changing back brings back what a case held before, if it wasn't changed in between.
     */
    zonkSetKind(kind) {
      if (kind === this.zonkKind) return;
      this.zonkKind = kind;
      for (let number = 0; number < this.zonkMiddles; number += 1) {
        const name = caseName(number);
        const old = this.getFieldValue(name);
        const memory = this.zonkKept.get(name);
        const unchanged = memory && String(memory.to) === String(old);
        const value = unchanged ? memory.from : (converted(old, kind) ?? (kind === STRING ? "" : 0));
        this.zonkKept.set(name, { from: old, to: value });
        const row = this.getInput(rowName(number));
        row.removeField(name);
        row.appendField(caseField(kind, value), name);
      }
    },

    /**
     * When a block of the other type goes in the space, or the block there changes type, such as
     * a variable block set to another variable, the cases change type to match.
     */
    zonkFollowValue(event) {
      if (isOpening() || this.isInFlyout || this.isDeadOrDying()) return;
      // Undo puts back each change itself, and records none.
      if (!event.recordUndo) return;
      const follows = [Blockly.Events.BLOCK_MOVE, Blockly.Events.BLOCK_CREATE, Blockly.Events.BLOCK_CHANGE];
      if (!follows.includes(event.type)) return;
      // The report of this block's own last change of type is not a change to follow. It can
      // arrive after the next variable is picked, and would put that change in the earlier one's
      // undo step.
      if (event.blockId === this.id && event.element === "mutation") return;
      const kind = typeInside(this);
      if (!kind || kind === this.zonkKind) return;
      const before = JSON.stringify(this.saveExtraState());
      // Undo takes back a group as one step. A change made outside a group, such as picking
      // another variable from a list, joins the group of the cases' change, so one undo takes
      // back both.
      if (!event.group) event.group = Blockly.utils.idGenerator.genUid();
      const group = Blockly.Events.getGroup();
      if (!group) Blockly.Events.setGroup(event.group);
      try {
        this.zonkSetKind(kind);
        const Change = Blockly.Events.get(Blockly.Events.BLOCK_CHANGE);
        Blockly.Events.fire(new Change(this, "mutation", null, before, JSON.stringify(this.saveExtraState())));
      } finally {
        if (!group) Blockly.Events.setGroup(false);
      }
    },
  };
}
