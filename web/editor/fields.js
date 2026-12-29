// The parts of blocks that Blockly can't make from data alone.

import { zonkBlockTextCss } from "/brand/blockly-theme.js";
import { make } from "./page.js";
import { MOST, spell, tidy } from "./morse.js";

const Blockly = globalThis.Blockly;

/** A list that never swaps a choice it doesn't know for another one, as Blockly's would. */
class FieldKeepsChoice extends Blockly.FieldDropdown {
  constructor(choices, unknown, config) {
    super(
      function () {
        const options = choices(this);
        const value = this.keptValue ?? null;
        const missing = value !== null && !options.some((option) => option[1] === value);
        return missing ? [[unknown(value), value], ...options] : options;
      },
      undefined,
      config,
    );
  }

  doClassValidation_(value) {
    if (typeof value !== "string") return null;
    this.keptValue = value;
    this.getOptions(false);
    return value;
  }
}

/**
 * The socket something is plugged into, as a white badge like the label on the board. Its
 * colors are set in editor.css, from the brand's tokens, over the ones Blockly gives it.
 */
class FieldSocket extends FieldKeepsChoice {
  constructor(options, config) {
    super(() => options, (socket) => `${socket} (not on this Pi)`, config);
  }

  static fromJson(config) {
    return new FieldSocket(config.options, config);
  }

  initView() {
    super.initView();
    this.fieldGroup_?.classList.add("zonk-socket");
  }
}

/** Tunes of the project that a block is in. Set by the editor. */
let tunesOf = () => [];
let openTune = () => {};
/** Says where tunes come from, and what opens the tune grid. */
export function useTunes(list, open) {
  tunesOf = list;
  openTune = open;
}

const NEW_TUNE = "zonk-new";
const EDIT_TUNE = "zonk-edit";

/** A tune from the project's list. */
class FieldTune extends FieldKeepsChoice {
  constructor(config) {
    super(
      (field) => {
        const tunes = tunesOf(field.getSourceBlock()?.workspace);
        const chosen = tunes.some((tune) => tune.id === field.keptValue);
        return [
          ...tunes.map((tune) => [tune.name, tune.id]),
          ...(chosen ? [["Change this tune…", EDIT_TUNE]] : []),
          ["New tune…", NEW_TUNE],
        ];
      },
      (value) => (value === "" ? "pick a tune" : "missing tune"),
      config,
    );
    this.setValue("");
  }

  static fromJson(config) {
    return new FieldTune(config);
  }

  onItemSelected_(menu, item) {
    const value = item.getValue();
    if (value === NEW_TUNE) openTune(this, null);
    else if (value === EDIT_TUNE) openTune(this, this.getValue());
    else this.setValue(value);
  }

  /** Shows a tune's new name. */
  refresh() {
    this.getOptions(false);
    this.doValueUpdate_(this.getValue());
    this.forceRerender();
  }
}

const NEW_MESSAGE = "zonk-new";

/** A message that stacks send each other. Blockly keeps it like a variable, so it can be renamed. */
class FieldMessage extends Blockly.FieldVariable {
  constructor(config) {
    super("message1", undefined, ["message"], "message", {
      ...config,
      variableTypes: ["message"],
      defaultType: "message",
    });
    this.menuGenerator_ = FieldMessage.choices;
  }

  static fromJson(config) {
    return new FieldMessage(config);
  }

  static choices() {
    const options = Blockly.FieldVariable.dropdownCreate.call(this);
    return options
      .map(([words, value]) => {
        if (value === "RENAME_VARIABLE_ID") return ["Rename this message…", value];
        if (value === "DELETE_VARIABLE_ID") return ["Delete this message", value];
        return [words, value];
      })
      .concat([["New message…", NEW_MESSAGE]]);
  }

  onItemSelected_(menu, item) {
    if (item.getValue() !== NEW_MESSAGE) {
      super.onItemSelected_(menu, item);
      return;
    }
    const { workspace } = this.getSourceBlock();
    Blockly.dialog.prompt("Name the new message", "", (name) => {
      if (!name) return;
      const map = workspace.getVariableMap();
      const found = map.getVariable(name, "message") ?? map.createVariable(name, "message");
      this.setValue(found.getId());
    });
  }
}

/** Morse code, with buttons for typing it and what it spells beside it. */
class FieldMorse extends Blockly.FieldTextInput {
  static fromJson(config) {
    return new FieldMorse(config.text, undefined, config);
  }

  doClassValidation_(value) {
    return value === null || value === undefined ? null : tidy(value);
  }

  getText_() {
    const typing = super.getText_();
    if (typing !== null) return typing;
    const spelled = spell(this.getValue());
    return spelled ? `${this.getValue()} = ${spelled}` : this.getValue();
  }

  showEditor_(event) {
    super.showEditor_(event);
    const input = this.htmlInput_;
    if (!input) return;
    // The buttons add to the code. With everything selected they would replace it.
    input.setSelectionRange(input.value.length, input.value.length);
    const spells = make("output", { class: "morse-spells" });
    const show = () => {
      spells.textContent = `Spells: ${spell(input.value) || "nothing yet"}`;
    };
    const key = (words, code) => make(
      "button",
      {
        type: "button",
        class: "z-btn z-plain",
        // Taking the focus would end the typing.
        onpointerdown: (press) => press.preventDefault(),
        onclick() {
          if (input.value.length + code.length > MOST) return;
          input.setRangeText(code, input.selectionStart, input.selectionEnd, "end");
          input.dispatchEvent(new Event("input"));
          input.focus();
        },
      },
      words,
    );
    input.addEventListener("input", show);
    show();
    const keys = make("div", { class: "morse-keys" },
      key("Dot", "."), key("Dash", "-"), key("Next letter", " "), key("Next word", "/"), spells);
    Blockly.DropDownDiv.getContentDiv().replaceChildren(keys);
    Blockly.DropDownDiv.setColour("var(--surface)", "var(--line)");
    // The text box already has the keyboard, and keeps it.
    Blockly.DropDownDiv.showPositionedByField(this, undefined, undefined, false);
  }
}

/** Something saved by a block that this Pi doesn't know. It is shown, and kept exactly. */
class FieldKept extends Blockly.FieldLabel {
  constructor(name) {
    super("");
    this.SERIALIZABLE = true;
    this.kept = null;
    this.label = name;
  }

  saveState() {
    return this.kept;
  }

  loadState(state) {
    this.kept = state;
    const words = typeof state === "object" ? "…" : String(state).slice(0, 20);
    this.setValue(`${this.label.toLowerCase()} ${words}`);
  }
}

const ICON = 24;
const GAP = 6;
const LINE = 2;
let masks = 0;

/**
 * The picture of a block's part, before its words and in their color, with a thin line between.
 * The icon file is a mask, so the color comes from the page: dark words on bright blocks, white
 * on deep ones. It shows nothing to a screen reader, as the words already name the part. It is an
 * image field, so zelos starts it at the block's edge as it does words, not past the notch.
 */
class FieldPart extends Blockly.FieldImage {
  constructor(src) {
    super(src, ICON + GAP + LINE, ICON, "");
    this.size_ = new Blockly.utils.Size(ICON + GAP + LINE, ICON);
  }

  initView() {
    const draw = Blockly.utils.dom.createSvgElement;
    const id = `zonk-part-${(masks += 1)}`;
    this.fieldGroup_.classList.add("zonk-part");
    const mask = draw("mask", { id, maskUnits: "userSpaceOnUse", x: 0, y: 0, width: ICON, height: ICON }, this.fieldGroup_);
    draw("image", { href: this.getValue(), width: ICON, height: ICON }, mask);
    draw("rect", { class: "zonk-part-icon", width: ICON, height: ICON, mask: `url(#${id})` }, this.fieldGroup_);
    draw("rect", { class: "zonk-part-line", x: ICON + GAP, y: 3, width: LINE, height: ICON - 6, rx: LINE / 2 }, this.fieldGroup_);
  }

  applyColour() {
    const style = this.getSourceBlock()?.getStyleName?.();
    this.fieldGroup_?.classList.toggle("is-bright", !!style && zonkBlockTextCss.includes(`.${style} `));
  }
}

Blockly.fieldRegistry.register("field_zonk_socket", FieldSocket);
Blockly.fieldRegistry.register("field_zonk_tune", FieldTune);
Blockly.fieldRegistry.register("field_zonk_message", FieldMessage);
Blockly.fieldRegistry.register("field_zonk_morse", FieldMorse);

/**
 * Keeps a "when" block's limit inside its reading's range in the unit picked on the block, as
 * the Pi sends it for each unit. A number now outside moves to the nearest end, so the block
 * shows what will run. A saved number past the end is moved before the block opens, in
 * `upgrade`, so the project doesn't look damaged.
 */
function followUnit(block, { field, ranges }) {
  const unit = block.getField(field);
  const limit = block.getField("LIMIT");
  if (!unit || !limit) return;
  const fit = (picked) => {
    const range = ranges[picked];
    if (range) limit.setConstraints(range.min, range.max, limit.getPrecision());
  };
  fit(unit.getValue());
  unit.setValidator((picked) => {
    fit(picked);
    return undefined;
  });
}

/** Makes blocks from the Pi's list. */
export function defineBlocks(definitions) {
  Blockly.defineBlocksWithJsonArray(
    definitions.map(({ zonk_icon, zonk_limits, ...definition }) => definition),
  );
  for (const { type, args0 = [], output, zonk_icon, zonk_limits } of definitions) {
    if (zonk_icon) {
      const { init } = Blockly.Blocks[type];
      Blockly.Blocks[type].init = function () {
        init.call(this);
        this.inputList[0].insertFieldAt(0, new FieldPart(zonk_icon));
      };
    }
    if (zonk_limits) {
      const { init } = Blockly.Blocks[type];
      Blockly.Blocks[type].init = function () {
        init.call(this);
        followUnit(this, zonk_limits);
      };
    }
    const slots = args0.filter((slot) => slot.type?.startsWith("input_") && slot.name);
    Blockly.Blocks[type].zonkShape = output === undefined ? "statement" : "value";
    Blockly.Blocks[type].zonkSlots = new Map(
      slots.map((slot) => [slot.name, slot.type === "input_statement" ? "statement" : "value"]),
    );
  }
}

/** Makes a placeholder that keeps everything a missing block had. */
export function definePlaceholder(type, { fields, inputs, value }) {
  Blockly.Blocks[type] = {
    zonkMissing: true,
    zonkShape: value ? "value" : "statement",
    zonkSlots: inputs,
    init() {
      this.setStyle("hood_blocks");
      const words = this.appendDummyInput().appendField(`missing block: ${type.split(":").slice(1).join(" ") || type}`);
      for (const name of fields) words.appendField(new FieldKept(name), name);
      for (const [name, shape] of inputs) {
        if (shape === "statement") this.appendStatementInput(name);
        else this.appendValueInput(name);
      }
      this.setInputsInline(true);
      if (value) {
        this.setOutput(true);
      } else {
        this.setPreviousStatement(true);
        this.setNextStatement(true);
      }
      this.setTooltip("This Pi doesn't have the module for this block.");
    },
    saveExtraState() {
      return this.zonkExtra ?? null;
    },
    loadExtraState(state) {
      this.zonkExtra = state;
    },
  };
}

/** "value", "statement", or nothing for a block this Pi doesn't know. */
export const shapeOf = (type) => Blockly.Blocks[type]?.zonkShape;
