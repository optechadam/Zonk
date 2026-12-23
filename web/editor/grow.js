// Blocks that grow: a "+" button adds a part and a "−" button takes the last one off, so a
// student never has to open a little workspace inside the block to change its shape.

import { zonkBlockTextCss } from "/brand/blockly-theme.js";

const Blockly = globalThis.Blockly;

/** Each button is a tap target this big, in workspace pixels. */
const SIZE = 44;
/**
 * The row of buttons is only this tall, so it doesn't make the block much bigger. The target
 * reaches past it, above and below, into the block's own padding.
 */
const HEIGHT = 28;
const RADIUS = 10;
const ARM = 5;
/** The row the buttons are on, at the bottom of the block. */
export const BUTTONS = "ZONK_GROW";
/** The most parts a block can grow to, so a held-down key can't make a block too big to use. */
export const MOST_PARTS = 50;

/** A round "+" or "−" button, in the color of its block's words. */
export class FieldGrow extends Blockly.FieldImage {
  constructor(adds, words) {
    super(" ", SIZE, HEIGHT, words, (field) => field.getSourceBlock()?.zonkGrow?.(adds));
    this.zonkAdds = adds;
    this.size_ = new Blockly.utils.Size(SIZE, HEIGHT);
  }

  initView() {
    const draw = Blockly.utils.dom.createSvgElement;
    const [x, y] = [SIZE / 2, HEIGHT / 2];
    this.fieldGroup_.classList.add("zonk-grow");
    const target = { class: "zonk-grow-target", y: (HEIGHT - SIZE) / 2, width: SIZE, height: SIZE };
    draw("rect", target, this.fieldGroup_);
    draw("circle", { class: "zonk-grow-ring", cx: x, cy: y, r: RADIUS }, this.fieldGroup_);
    const across = `M${x - ARM} ${y}h${ARM * 2}`;
    const down = this.zonkAdds ? `M${x} ${y - ARM}v${ARM * 2}` : "";
    draw("path", { class: "zonk-grow-sign", d: across + down }, this.fieldGroup_);
  }

  applyColour() {
    const style = this.getSourceBlock()?.getStyleName?.();
    this.fieldGroup_?.classList.toggle("is-bright", !!style && zonkBlockTextCss.includes(`.${style} `));
  }
}

/** A count from a saved block: a whole number from `least` to `MOST_PARTS`. */
function partsFrom(saved, least) {
  const count = Number.isInteger(saved) ? saved : least;
  return Math.min(Math.max(count, least), MOST_PARTS);
}

/**
 * What a block needs to grow. Its parts are some middle parts, at least `least`, and an end part
 * after them. The first "+" adds the end; each "+" after that adds a middle part just above it.
 * "−" takes off the last middle part, or the end once only `least` middle parts are left. Blocks
 * inside a part that is taken off stay on the workspace.
 *
 * `spec` has:
 * - `least`: how many middle parts the block always has.
 * - `saved`: the names its counts are saved under, as `{ middles, end }`.
 * - `middle`: `{ add(block, number), inputs(number) }` adds middle part `number`, counting from
 *   0, and names its inputs.
 * - `end`: `{ add(block), inputs }` adds the end part, and names its inputs.
 * - `words`: `{ add, takeOff }`, what each button is called for a screen reader.
 *
 * The block calls `zonkStartGrowing()` at the end of its `init`.
 */
export function growing(spec) {
  return {
    zonkStartGrowing() {
      this.zonkMiddles = 0;
      this.zonkEnd = false;
      this.appendDummyInput(BUTTONS)
        .appendField(new FieldGrow(false, spec.words.takeOff), "ZONK_TAKE_OFF")
        .appendField(new FieldGrow(true, spec.words.add), "ZONK_ADD");
      this.zonkReshape(spec.least, false);
    },

    saveExtraState() {
      return { [spec.saved.middles]: this.zonkMiddles, [spec.saved.end]: this.zonkEnd };
    },

    loadExtraState(state) {
      this.zonkReshape(partsFrom(state?.[spec.saved.middles], spec.least), state?.[spec.saved.end] === true);
    },

    /** Gives the block this many middle parts, and the end part or not. */
    zonkReshape(middles, end) {
      while (this.zonkMiddles > middles) {
        this.zonkMiddles -= 1;
        for (const name of spec.middle.inputs(this.zonkMiddles)) this.removeInput(name);
      }
      while (this.zonkMiddles < middles) {
        spec.middle.add(this, this.zonkMiddles);
        for (const name of spec.middle.inputs(this.zonkMiddles)) this.moveInputBefore(name, BUTTONS);
        this.zonkMiddles += 1;
      }
      if (end && !this.zonkEnd) spec.end.add(this);
      if (!end && this.zonkEnd) for (const name of spec.end.inputs) this.removeInput(name);
      this.zonkEnd = end;
      if (end) for (const name of spec.end.inputs) this.moveInputBefore(name, BUTTONS);
      this.getField("ZONK_TAKE_OFF")?.setVisible(end || middles > spec.least);
      this.getField("ZONK_ADD")?.setVisible(!end || middles < MOST_PARTS);
    },

    /** What "+" or "−" does, as one step that undo takes back. */
    zonkGrow(adds) {
      if (this.isInFlyout || !this.isEditable()) return;
      let middles = this.zonkMiddles;
      let end = this.zonkEnd;
      if (adds && !end) end = true;
      else if (adds) middles = Math.min(middles + 1, MOST_PARTS);
      else if (middles > spec.least) middles -= 1;
      else end = false;
      const before = JSON.stringify(this.saveExtraState());
      const group = Blockly.Events.getGroup();
      if (!group) Blockly.Events.setGroup(true);
      try {
        this.zonkReshape(middles, end);
        const after = JSON.stringify(this.saveExtraState());
        if (after !== before) {
          const Change = Blockly.Events.get(Blockly.Events.BLOCK_CHANGE);
          Blockly.Events.fire(new Change(this, "mutation", null, before, after));
        }
      } finally {
        if (!group) Blockly.Events.setGroup(false);
      }
    },
  };
}
