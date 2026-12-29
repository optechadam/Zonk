// Zonk Blockly theme — generated from tokens.json by zonk-brand. Do not edit by hand.
// Written for Blockly's Theme API (Blockly 13). Category names in the toolbox use
// categorystyle="<name>_category"; custom blocks use style "<name>_blocks".
import * as Blockly from "blockly/core";

const blockStyles = {
  "events_blocks": {
    "colourPrimary": "#ffcc00",
    "colourSecondary": "#ffde59",
    "colourTertiary": "#b38f00",
    "hat": "cap"
  },
  "hat_blocks": {
    "colourPrimary": "#ffcc00",
    "colourSecondary": "#ffde59",
    "colourTertiary": "#b38f00",
    "hat": "cap"
  },
  "control_blocks": {
    "colourPrimary": "#ff8f1f",
    "colourSecondary": "#ffb66d",
    "colourTertiary": "#b36416"
  },
  "loop_blocks": {
    "colourPrimary": "#ff8f1f",
    "colourSecondary": "#ffb66d",
    "colourTertiary": "#b36416"
  },
  "procedure_blocks": {
    "colourPrimary": "#ff8f1f",
    "colourSecondary": "#ffb66d",
    "colourTertiary": "#b36416"
  },
  "lights_blocks": {
    "colourPrimary": "#ff4d1a",
    "colourSecondary": "#ff8b6a",
    "colourTertiary": "#b33612"
  },
  "sound_blocks": {
    "colourPrimary": "#1d4ed8",
    "colourSecondary": "#6c8ce6",
    "colourTertiary": "#143797"
  },
  "sensors_blocks": {
    "colourPrimary": "#2ec4b6",
    "colourSecondary": "#77d9d0",
    "colourTertiary": "#20897f"
  },
  "motion_blocks": {
    "colourPrimary": "#0f766e",
    "colourSecondary": "#63a6a1",
    "colourTertiary": "#0b534d"
  },
  "screen_blocks": {
    "colourPrimary": "#9bcb3c",
    "colourSecondary": "#bedd80",
    "colourTertiary": "#6d8e2a"
  },
  "math_blocks": {
    "colourPrimary": "#1f4d14",
    "colourSecondary": "#6d8b66",
    "colourTertiary": "#16360e"
  },
  "text_blocks": {
    "colourPrimary": "#1f4d14",
    "colourSecondary": "#6d8b66",
    "colourTertiary": "#16360e"
  },
  "logic_blocks": {
    "colourPrimary": "#6cc0f5",
    "colourSecondary": "#9fd6f9",
    "colourTertiary": "#4c86ac"
  },
  "variables_blocks": {
    "colourPrimary": "#b54a1a",
    "colourSecondary": "#cf896a",
    "colourTertiary": "#7f3412"
  },
  "variable_blocks": {
    "colourPrimary": "#b54a1a",
    "colourSecondary": "#cf896a",
    "colourTertiary": "#7f3412"
  },
  "variable_dynamic_blocks": {
    "colourPrimary": "#b54a1a",
    "colourSecondary": "#cf896a",
    "colourTertiary": "#7f3412"
  },
  "lists_blocks": {
    "colourPrimary": "#2a6f97",
    "colourSecondary": "#75a1bb",
    "colourTertiary": "#1d4e6a"
  },
  "list_blocks": {
    "colourPrimary": "#2a6f97",
    "colourSecondary": "#75a1bb",
    "colourTertiary": "#1d4e6a"
  },
  "functions_blocks": {
    "colourPrimary": "#7a5200",
    "colourSecondary": "#a98f59",
    "colourTertiary": "#553900",
    "hat": "cap"
  },
  "hood_blocks": {
    "colourPrimary": "#3d4451",
    "colourSecondary": "#81858e",
    "colourTertiary": "#2b3039"
  }
};

const categoryStyles = {
  "events_category": {
    "colour": "#ffcc00"
  },
  "control_category": {
    "colour": "#ff8f1f"
  },
  "lights_category": {
    "colour": "#ff4d1a"
  },
  "sound_category": {
    "colour": "#1d4ed8"
  },
  "sensors_category": {
    "colour": "#2ec4b6"
  },
  "motion_category": {
    "colour": "#0f766e"
  },
  "screen_category": {
    "colour": "#9bcb3c"
  },
  "math_category": {
    "colour": "#1f4d14"
  },
  "logic_category": {
    "colour": "#6cc0f5"
  },
  "variables_category": {
    "colour": "#b54a1a"
  },
  "lists_category": {
    "colour": "#2a6f97"
  },
  "functions_category": {
    "colour": "#7a5200"
  },
  "hood_category": {
    "colour": "#3d4451"
  }
};

const fontStyle = {"family":"\"Rubik\", \"Arial Black\", sans-serif","weight":"600","size":14};

export const zonkLight = Blockly.Theme.defineTheme("zonk-light", {
  base: Blockly.Themes.Classic,
  blockStyles,
  categoryStyles,
  componentStyles: {
  "workspaceBackgroundColour": "#fff6db",
  "toolboxBackgroundColour": "#ffe9a3",
  "toolboxForegroundColour": "#14161f",
  "flyoutBackgroundColour": "#ffe9a3",
  "flyoutForegroundColour": "#14161f",
  "flyoutOpacity": 1,
  "scrollbarColour": "#8a7f63",
  "scrollbarOpacity": 0.6,
  "insertionMarkerColour": "#14161f",
  "insertionMarkerOpacity": 0.3,
  "cursorColour": "#1d4ed8",
  "selectedGlowColour": "#1d4ed8",
  "markerColour": "#1d4ed8"
},
  fontStyle,
  startHats: true,
});

export const zonkDark = Blockly.Theme.defineTheme("zonk-dark", {
  base: Blockly.Themes.Classic,
  blockStyles,
  categoryStyles,
  componentStyles: {
  "workspaceBackgroundColour": "#14161f",
  "toolboxBackgroundColour": "#22252f",
  "toolboxForegroundColour": "#fff6db",
  "flyoutBackgroundColour": "#22252f",
  "flyoutForegroundColour": "#fff6db",
  "flyoutOpacity": 1,
  "scrollbarColour": "#7d7a70",
  "scrollbarOpacity": 0.6,
  "insertionMarkerColour": "#fff6db",
  "insertionMarkerOpacity": 0.3,
  "cursorColour": "#ffcc00",
  "selectedGlowColour": "#ffcc00",
  "markerColour": "#ffcc00"
},
  fontStyle,
  startHats: true,
});

// Words on bright blocks are night, not Blockly's default white: their own
// words, the words of a list on them, and their pictures, which are drawn white.
// Blockly puts the block's style name on the block's SVG group; check these
// selectors against your renderer if the words stay white.
export const zonkBlockTextCss = `.blocklySvg .events_blocks > g > text.blocklyText.blocklyFieldText,
.blocklySvg .hat_blocks > g > text.blocklyText.blocklyFieldText,
.blocklySvg .control_blocks > g > text.blocklyText.blocklyFieldText,
.blocklySvg .loop_blocks > g > text.blocklyText.blocklyFieldText,
.blocklySvg .procedure_blocks > g > text.blocklyText.blocklyFieldText,
.blocklySvg .lights_blocks > g > text.blocklyText.blocklyFieldText,
.blocklySvg .sensors_blocks > g > text.blocklyText.blocklyFieldText,
.blocklySvg .screen_blocks > g > text.blocklyText.blocklyFieldText,
.blocklySvg .logic_blocks > g > text.blocklyText.blocklyFieldText { fill: #14161f; }
.injectionDiv .events_blocks > g > text.blocklyDropdownText,
.injectionDiv .hat_blocks > g > text.blocklyDropdownText,
.injectionDiv .control_blocks > g > text.blocklyDropdownText,
.injectionDiv .loop_blocks > g > text.blocklyDropdownText,
.injectionDiv .procedure_blocks > g > text.blocklyDropdownText,
.injectionDiv .lights_blocks > g > text.blocklyDropdownText,
.injectionDiv .sensors_blocks > g > text.blocklyDropdownText,
.injectionDiv .screen_blocks > g > text.blocklyDropdownText,
.injectionDiv .logic_blocks > g > text.blocklyDropdownText { fill: #14161f !important; }
.injectionDiv .events_blocks > g > image,
.injectionDiv .hat_blocks > g > image,
.injectionDiv .control_blocks > g > image,
.injectionDiv .loop_blocks > g > image,
.injectionDiv .procedure_blocks > g > image,
.injectionDiv .lights_blocks > g > image,
.injectionDiv .sensors_blocks > g > image,
.injectionDiv .screen_blocks > g > image,
.injectionDiv .logic_blocks > g > image { filter: invert(1); }`;

export function injectZonkBlockText(doc = document) {
  if (doc.getElementById("zonk-block-text")) return;
  const s = doc.createElement("style");
  s.id = "zonk-block-text";
  s.textContent = zonkBlockTextCss;
  doc.head.appendChild(s);
}
