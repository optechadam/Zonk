# Brand files

- `tokens.json` is the source of truth for colors, type, spacing and radius. After editing it, run `just tokens` to rebuild `tokens.css` and `blockly-theme.js`. The generator is the `zonk-brand` crate.
- `zonk.css` holds the component classes (`z-btn`, `z-card`, `z-msg`, `z-block`, `z-socket`). Load `tokens.css` first.
- `README.md` is the brand book: voice, color, blocks, logo, motion.
- `icons/drawers/` holds one icon for each block drawer. The editor shows each on a tile in its drawer's color.
- `icons/parts/` holds one icon for each kind of part. Each part's blocks start with it. See Icons in the brand book.

## Using the Blockly theme

```js
import { zonkLight, zonkDark, injectZonkBlockText } from "./brand/blockly-theme.js";
injectZonkBlockText();                       // night words on bright blocks
Blockly.inject(div, { theme: zonkLight, toolbox });
```

Custom blocks use `style: "<category>_blocks"` (events, control, math, variables, lights, sound, sensors, motion, hood). Toolbox categories use `categorystyle: "<category>_category"`.

## Licenses

- Fonts in `fonts/` are under the SIL Open Font License 1.1. Their license files sit beside them and must stay with the fonts.
- The Zonk name, logos, burst icon and mascot, Rev, are the project's brand. They are not covered by the code license. All rights reserved. You may use the name and logo to refer to Zonk, as long as you don't suggest that the project made or endorses your work.
