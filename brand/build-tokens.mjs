// Builds brand/tokens.css and brand/blockly-theme.js from brand/tokens.json.
// Run from the repo root:  node brand/build-tokens.mjs
// tokens.json is the source of truth. Edit it, then rerun this script.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const t = JSON.parse(readFileSync(join(here, "tokens.json"), "utf8"));
const themes = t.color.themes.map((x) => x.id); // ["light", "dark"]

// ---- resolve color values per theme ({alias} support)
function colors(theme) {
  const raw = {};
  for (const k of t.color.tokens) {
    raw[k.name] = typeof k.value === "string" ? k.value : k.value[theme] ?? k.value[themes[0]];
  }
  const out = {};
  const get = (n, seen = new Set()) => {
    const v = raw[n];
    if (typeof v === "string" && v.startsWith("{")) {
      const ref = v.slice(1, -1);
      if (seen.has(ref)) throw new Error(`alias loop at ${n}`);
      seen.add(ref);
      return get(ref, seen);
    }
    return v;
  };
  for (const n of Object.keys(raw)) out[n] = get(n);
  return out;
}

// ---- tokens.css
const fams = t.type.families;
const fontFaces = t.type.fonts
  .map((f) => `@font-face{font-family:"${f.family}";src:url("./${f.file}") format("woff2");font-weight:${f.weight};font-style:${f.style ?? "normal"};font-display:swap}`)
  .join("\n");
const block = (c) => Object.entries(c).map(([k, v]) => `  --${k}: ${v};`).join("\n");
const sizes = [...t.spacing.tokens, ...t.radius.tokens].map((x) => `  --${x.name}: ${x.value};`).join("\n");
const light = colors("light"), dark = colors("dark");
const css = `/* Zonk — generated from tokens.json by build-tokens.mjs. Do not edit by hand. */
${fontFaces}
:root {
${block(light)}
${sizes}
  --font-display: ${fams.display};
  --font-body: ${fams.body};
  --font-code: ${fams.code};
}
[data-theme="dark"] {
${block(dark)}
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
${block(dark).replace(/^/gm, "  ")}
  }
}
`;
writeFileSync(join(here, "tokens.css"), css);

// ---- blockly-theme.js
const mix = (hex, to, amt) => {
  const a = hex.match(/\w\w/g).map((x) => parseInt(x, 16));
  const b = to.match(/\w\w/g).map((x) => parseInt(x, 16));
  return "#" + a.map((v, i) => Math.round(v + (b[i] - v) * amt).toString(16).padStart(2, "0")).join("");
};
// Zonk category -> the Blockly style names that use it (built-in styles included)
const map = {
  events: ["events_blocks", "hat_blocks"],
  control: ["control_blocks", "loop_blocks", "logic_blocks", "procedure_blocks"],
  math: ["math_blocks", "text_blocks"],
  variables: ["variables_blocks", "variable_blocks", "variable_dynamic_blocks", "list_blocks"],
  lights: ["lights_blocks"],
  sound: ["sound_blocks"],
  sensors: ["sensors_blocks"],
  motion: ["motion_blocks"],
  hood: ["hood_blocks"],
};
const bright = new Set(["events", "control", "lights", "sensors"]);
const c = light; // block colors are the same in both themes
const blockStyles = {}, categoryStyles = {}, textRules = [];
for (const [cat, styles] of Object.entries(map)) {
  const base = c[`cat-${cat}`];
  for (const s of styles) {
    blockStyles[s] = {
      colourPrimary: base,
      colourSecondary: mix(base, "#ffffff", 0.35),
      colourTertiary: mix(base, "#000000", 0.3),
      ...(cat === "events" ? { hat: "cap" } : {}),
    };
    if (bright.has(cat)) textRules.push(`.blocklySvg .${s} > g > text.blocklyText.blocklyFieldText`);
  }
  categoryStyles[`${cat}_category`] = { colour: base };
}
const comp = (x) => ({
  workspaceBackgroundColour: x.surface,
  toolboxBackgroundColour: x["surface-tint"],
  toolboxForegroundColour: x.ink,
  flyoutBackgroundColour: x["surface-tint"],
  flyoutForegroundColour: x.ink,
  flyoutOpacity: 1,
  scrollbarColour: x.line,
  scrollbarOpacity: 0.6,
  insertionMarkerColour: x.ink,
  insertionMarkerOpacity: 0.3,
  cursorColour: x.focus,
  selectedGlowColour: x.focus,
  markerColour: x.focus,
});
const fontStyle = { family: fams.display, weight: "600", size: 14 };
const js = `// Zonk Blockly theme — generated from tokens.json by build-tokens.mjs. Do not edit by hand.
// Written for Blockly's Theme API (Blockly 13). Category names in the toolbox use
// categorystyle="<name>_category"; custom blocks use style "<name>_blocks".
import * as Blockly from "blockly/core";

const blockStyles = ${JSON.stringify(blockStyles, null, 2)};

const categoryStyles = ${JSON.stringify(categoryStyles, null, 2)};

const fontStyle = ${JSON.stringify(fontStyle)};

export const zonkLight = Blockly.Theme.defineTheme("zonk-light", {
  base: Blockly.Themes.Classic,
  blockStyles,
  categoryStyles,
  componentStyles: ${JSON.stringify(comp(light), null, 2)},
  fontStyle,
  startHats: true,
});

export const zonkDark = Blockly.Theme.defineTheme("zonk-dark", {
  base: Blockly.Themes.Classic,
  blockStyles,
  categoryStyles,
  componentStyles: ${JSON.stringify(comp(dark), null, 2)},
  fontStyle,
  startHats: true,
});

// Words on bright blocks are night, not Blockly's default white.
// Blockly puts the block's style name on the block's SVG group; check this
// selector against your renderer if the words stay white.
export const zonkBlockTextCss = \`${textRules.join(",\n")} { fill: ${c["on-bright"]}; }\`;

export function injectZonkBlockText(doc = document) {
  if (doc.getElementById("zonk-block-text")) return;
  const s = doc.createElement("style");
  s.id = "zonk-block-text";
  s.textContent = zonkBlockTextCss;
  doc.head.appendChild(s);
}
`;
writeFileSync(join(here, "blockly-theme.js"), js);
console.log("wrote tokens.css and blockly-theme.js");
