// Blocks that grow: a "+" button adds a part and a "−" button takes the last one off, so a
// student never has to open a little workspace inside the block to change its shape. The part at
// the end, such as an "if" block's else, has buttons of its own, so it is never needed.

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
/** How round a button with words is: a pill a little taller than a round button, so its words have room. */
const PILL_RADIUS = 12;
/** Space inside a button with words, between its outline, its sign and its words. */
const GAP = 7;
/** The row the buttons are on, at the bottom of the block. */
export const BUTTONS = "ZONK_GROW";
/** The buttons, by name, and what each does. */
export const ADD = "ZONK_ADD";
export const TAKE_OFF = "ZONK_TAKE_OFF";
export const ADD_END = "ZONK_ADD_END";
export const TAKE_OFF_END = "ZONK_TAKE_OFF_END";
/** The most parts a block can grow to, so a held-down key can't make a block too big to use. */
export const MOST_PARTS = 50;

/**
 * A round "+" or "−" button, in the color of its block's words. One with words, such as
 * "+ else", is as wide as they need.
 */
export class FieldGrow extends Blockly.FieldImage {
  constructor(action, words, label = "") {
    super(" ", SIZE, HEIGHT, words, (field) => field.getSourceBlock()?.zonkGrow?.(action));
    this.zonkAdds = action === ADD || action === ADD_END;
    this.zonkLabel = label;
    this.size_ = new Blockly.utils.Size(SIZE, HEIGHT);
  }

  initView() {
    const draw = Blockly.utils.dom.createSvgElement;
    this.fieldGroup_.classList.add("zonk-grow");
    let width = SIZE;
    let x = SIZE / 2;
    const y = HEIGHT / 2;
    const ring = { class: "zonk-grow-ring" };
    if (this.zonkLabel) {
      const constants = this.getConstants();
      // Its own font, the same as the block's words, and its own color, the same as the sign's.
      const font = `${constants.FIELD_TEXT_FONTWEIGHT} ${constants.FIELD_TEXT_FONTSIZE}pt ${constants.FIELD_TEXT_FONTFAMILY}`;
      const text = draw("text", { class: "zonk-grow-words", y, "dominant-baseline": "central", style: `font: ${font}` });
      text.textContent = this.zonkLabel;
      const words = Blockly.utils.dom.getFastTextWidth(
        text,
        constants.FIELD_TEXT_FONTSIZE,
        constants.FIELD_TEXT_FONTWEIGHT,
        constants.FIELD_TEXT_FONTFAMILY,
      );
      const inside = GAP + ARM * 2 + GAP + words + GAP;
      const left = Math.max((SIZE - inside) / 2, 1);
      width = Math.max(SIZE, inside + 2);
      x = left + GAP + ARM;
      text.setAttribute("x", `${x + ARM + GAP}`);
      Object.assign(ring, { x: left, y: y - PILL_RADIUS, width: inside, height: PILL_RADIUS * 2, rx: PILL_RADIUS });
      this.size_ = new Blockly.utils.Size(width, HEIGHT);
      draw("rect", { class: "zonk-grow-target", y: (HEIGHT - SIZE) / 2, width, height: SIZE }, this.fieldGroup_);
      draw("rect", ring, this.fieldGroup_);
      this.fieldGroup_.append(text);
    } else {
      draw("rect", { class: "zonk-grow-target", y: (HEIGHT - SIZE) / 2, width, height: SIZE }, this.fieldGroup_);
      draw("circle", { ...ring, cx: x, cy: y, r: RADIUS }, this.fieldGroup_);
    }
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
 * after them, which it may have or not. "+" adds a middle part, just above the end part, and "−"
 * takes off the last one. The end part has a button with words to add it, and its own "−" to take
 * it off. Blocks inside a part that is taken off stay on the workspace. A block can have only
 * middle parts, as a list has, or only an end part, as "numbers from" has.
 *
 * `spec` has:
 * - `least`: how many middle parts the block always has. None, if it isn't given.
 * - `saved`: the names its counts are saved under, as `{ middles, end }`.
 * - `middle`: `{ add(block, number), inputs(number) }` adds middle part `number`, counting from
 *   0, and names its inputs. Left out by a block with no middle parts.
 * - `end`: `{ add(block), inputs, label }` adds the end part, names its inputs, the first of which
 *   gets the end part's "−", and says what its button adds, such as "else". Left out by a block
 *   with no end part.
 * - `words`: `{ add, takeOff, addEnd, takeOffEnd }`, what each button is called for a screen reader.
 *
 * The block calls `zonkStartGrowing()` at the end of its `init`.
 */
export function growing(spec) {
  const least = spec.least ?? 0;
  const most = spec.middle ? MOST_PARTS : 0;
  return {
    zonkStartGrowing() {
      this.zonkMiddles = 0;
      this.zonkEnd = false;
      const row = this.appendDummyInput(BUTTONS);
      if (spec.middle) {
        row.appendField(new FieldGrow(TAKE_OFF, spec.words.takeOff), TAKE_OFF)
          .appendField(new FieldGrow(ADD, spec.words.add), ADD);
      }
      if (spec.end) row.appendField(new FieldGrow(ADD_END, spec.words.addEnd, spec.end.label), ADD_END);
      this.zonkReshape(least, false);
    },

    saveExtraState() {
      const state = {};
      if (spec.middle) state[spec.saved.middles] = this.zonkMiddles;
      if (spec.end) state[spec.saved.end] = this.zonkEnd;
      return state;
    },

    loadExtraState(state) {
      const middles = spec.middle ? partsFrom(state?.[spec.saved.middles], least) : 0;
      this.zonkReshape(middles, Boolean(spec.end) && state?.[spec.saved.end] === true);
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
      if (end && !this.zonkEnd) {
        spec.end.add(this);
        this.getInput(spec.end.inputs[0]).appendField(new FieldGrow(TAKE_OFF_END, spec.words.takeOffEnd), TAKE_OFF_END);
      }
      if (!end && this.zonkEnd) for (const name of spec.end.inputs) this.removeInput(name);
      this.zonkEnd = end;
      if (end) for (const name of spec.end.inputs) this.moveInputBefore(name, BUTTONS);
      const shown = [[TAKE_OFF, middles > least], [ADD, middles < most], [ADD_END, !end]]
        .filter(([name]) => this.getField(name));
      for (const [name, show] of shown) this.getField(name).setVisible(show);
      // A row with no button left takes no room.
      this.getInput(BUTTONS).setVisible(shown.some(([, show]) => show));
    },

    /** What a button does, as one step that undo takes back. */
    zonkGrow(action) {
      if (this.isInFlyout || !this.isEditable()) return;
      let middles = this.zonkMiddles;
      let end = this.zonkEnd;
      if (action === ADD) middles = Math.min(middles + 1, most);
      else if (action === TAKE_OFF) middles = Math.max(middles - 1, least);
      else if (action === ADD_END) end = true;
      else if (action === TAKE_OFF_END) end = false;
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
