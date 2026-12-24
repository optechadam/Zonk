Zonk is block coding for real buttons, buzzers, lights and sensors. The brand is loud, quick, retro and a bit silly, because pressing a button and making something happen should feel that way. Its readers are 10 to 12 years old, plus the teacher standing behind them.

## The idea

In the military, when a leader yells "Zonk!" during physical training, everyone takes off running. In Zonk you press the button and your code takes off.

Three shapes carry that idea:

- **The block.** A notch in the top edge and a matching tab on the bottom edge. It is cut into the Z, the mascot and every program.
- **The snap.** The ! in the logo is two blocks. The bar ends in a tab and the dot has a matching notch. At rest they sit apart. When Run is pressed they click together.
- **The lean.** The logo and headlines tilt forward 9 degrees, as if already moving.

## How Zonk talks

Write to one kid, as "you". Use short sentences and everyday words. Say what happened, then what to try.

| Write | Instead of |
|---|---|
| I can't hear the distance sensor on I2C. Is it plugged in? | Error: sensor timeout (0x29) |
| Two things are using D5. Move one to another socket. | Resource conflict |
| Saved! This will run when the Pi turns on. | Autostart enabled |
| Stopped. | Process terminated |

- Zonk may be silly when things go well. It is calm and clear when they don't.
- Never blame the kid, and never joke about a mistake.
- Use sentence case everywhere. The only all-capitals word is **ZONK!**, in the logo and on the Run button.
- One exclamation mark at most. No emoji.
- Write the name as "Zonk". Use "zonk" only for the program and package name.
- Tagline: "Yell Zonk and everything runs!"

## Color

The palette is Arcade: cabinet yellow, blaze orange and near-black.

- `yellow` is the brand's ground. Give it big, flat areas: covers, banners, the top of a page.
- `night` is the ink on yellow, and the dark half of a banner.
- `blaze` is for the Run button and the dot of the !. In the block palette it also marks lights. Use it small.
- Set text in `ink` on `surface` or `surface-tint`. Use `ink-muted` for captions only.
- Bright fills (`yellow`, `blaze`, `cat-events`, `cat-control`, `cat-logic`, `cat-lights`, `cat-sensors`, `cat-screen`) take `on-bright` words. Deep fills (`cat-sound`, `cat-motion`, `cat-math`, `cat-variables`, `cat-lists`, `cat-functions`, `cat-hood`) take `on-deep` words. Never swap them.
- Every block says what it does in words. Never ask a kid to tell blocks apart by color alone.
- Stop is never red and Run is never green. They differ by word, shape and lightness, so color-blind kids can use them.
- No pink or purple anywhere in the brand.
- Flat color only. No gradients, shadows or glows.

## Blocks

Blocks are grouped by what they do, not by which wire they use. There are eleven categories.

| Tier | Categories |
|---|---|
| Coding | `cat-events`, `cat-control`, `cat-math`, `cat-logic`, `cat-variables`, `cat-lists`, `cat-functions` |
| Devices | `cat-lights`, `cat-sound`, `cat-sensors`, `cat-motion`, `cat-screen` |
| Under the hood | `cat-hood`: raw pins, PWM, analog, I2C and UART |

- A device block shows its socket in a white badge (`socket`) with the name printed on the board: `D5`, `A0`, `I2C`, `UART`. Kids learn the buses from the badge, not from color.
- Under the hood blocks live in their own drawer, closed until a teacher or a kid turns it on. They share one gunmetal color. Each says its bus first in words: "i2c read", "uart send", "pin write".
- `cat-math` and `cat-hood` are close in lightness. They are never in the same drawer, so keep it that way.
- In slow motion, every block but the ones running rests in `block-resting`, a warm gray, and keeps its own words: both `on-bright` and `on-deep` read on it. It is never a block's own color, and the running block keeps its outline, so color isn't the only sign.

## Type

- **Rubik**, heavy and italic, for headlines: `display`, `title`, `heading`. Keep headlines under about eight words.
- **Rubik** at weight 600, upright, for words on blocks and buttons: `block`, `button`.
- **Atkinson Hyperlegible Next** for everything people read: `body`, `body-small`. The Braille Institute designed it to keep similar letters distinct, such as I, l and 1.
- **Atkinson Hyperlegible Mono** for pin names and module files: `code`.
- Never set body text in italics or below 14px.

## Logo

The wordmark is **ZONK!** in block letters. The Z is taller than the rest and carries the block notch and tab. O, N and K are plain block letters with square corners. The ! is the snap: a bar with a tab and a `blaze` dot with a notch.

- `zonk-logo.svg` is the resting logo, with the ! open. Use it everywhere by default.
- `zonk-logo-clicked.svg` is the pressed state, with the ! snapped shut. Use it only to show motion: the Run button's pressed state, a loading or "running" moment, or a two-frame animation between open and clicked.
- Use the night logo on yellow or cream, and the reversed logo on night or any dark color. The dot stays `blaze` in both.
- Use the black and white versions for stamps, engraving and single-color printing.
- `zonk-mark.svg` is the Z! on its own, for square spaces like avatars and stickers.
- Keep clear space around the logo equal to the height of the ! dot.
- Smallest size: 96px or 24mm wide. Below that, use the plain Z (`favicon.svg`). Below about 24px the ! gets cramped.
- Don't straighten it, outline it, recolor the letters, fill in a notch or put it on a photo.

## The burst

The ZONK! burst is the Z! mark on a yellow comic starburst with a night outline. Use it for stickers, posters and the flash when Run is pressed. One per page, never in error messages.

## The mascot

The mascot is **Rev**, the running block. Rev is for welcome screens, empty pages, stickers and classroom posters, and beside the ZONK! button while a project is open. There it stands on the `yellow` bar to the right of ZONK!, a little taller than the button. While blocks run it runs on the spot in two frames, one arm up and the other down, then the other way round, each arm against its leg. It stands still with reduced motion. The welcome page has its own runner, so it isn't beside ZONK! there. It's a `blaze` block with the notch and tab, big eyes, a yelling mouth and teal sneakers. Use one per page. It always runs to the right. Use the dark version on night, because its arms and legs are cream. Keep it away from error messages.

## Layout and motion

- Space things with `space-1` to `space-5`. Blocks use `radius-block`, cards use `radius-card`, buttons and values use `radius-pill`.
- Everything a kid taps is at least 44px tall.
- Show keyboard focus as a solid 3px `focus` outline with a 3px gap.
- Motion is quick, 150ms or less, and always means something: a press, a snap, a running script. The !'s open-to-clicked snap is the signature move. Turn it off when the device asks for reduced motion, and show the resting logo instead.

## Icons

Label every control with a word. Run uses a solid triangle and Stop uses a solid square, both drawn in the button's text color.

Each block drawer has an icon, so a drawer can be told apart by more than its color. That matters for kids who see some colors alike, and it leaves room for more drawers than there are colors. The icon sits on a rounded tile in the drawer's color, beside the drawer's name, and the picked drawer's tile gets a ring.

| Drawer | Icon |
|---|---|
| Events | Lightning bolt |
| Control | Two arrows going round |
| Lights | Bulb |
| Sound | Speaker with waves |
| Sensors | Signal waves |
| Motion | Gear |
| Screen | Screen with two lines |
| Operators | + − × = |
| Logic | Switch |
| Variables | Box |
| Lists | Three dots, each with a line |
| Functions | Braces |

Each block for a part starts with that part's icon, then a thin line, then the words. The icon and the line take the words' color: `on-bright` on bright blocks and `on-deep` on deep ones. Blocks that share a drawer's color are told apart this way, and kids can match a block to the part in their hand. A new part gets no new color: it joins the drawer it fits and picks the icon it is most like.

| Part | Icon | Name in a module file |
|---|---|---|
| Button | Round button seen from above | `button` |
| LED | Dome with two legs, one shorter | `led` |
| Buzzer | Cylinder with a hole on top | `buzzer` |
| Distance sensor | Two round eyes on a board | `distance` |
| Knob | Dial with a pointer | `knob` |
| Light sensor | Sun | `light` |
| Moisture sensor | Drop | `moisture` |
| Motion sensor | Dome with ridges | `motion` |
| Sound sensor | Microphone | `sound` |
| Touch sensor | Finger tapping | `touch` |
| Temperature and humidity sensor | Thermometer and drop | `temperature` |
| Relay | Switch from a circuit diagram | `relay` |
| 16 x 2 LCD | Wide screen with two rows of letter boxes | `lcd` |
| LCD RGB Backlight | Screen with light shining from it | `color_lcd` |

The icons are in `icons/drawers/` and `icons/parts/`. Draw a new one the same way: a 24 by 24 grid, round line ends and corners, lines 2.2 wide, and one color, `#14161F`. The editor uses the icon as a mask and fills it with the words' color for the tile, `on-bright` or `on-deep`, so the file's own color is never seen. Always show the drawer's name beside its icon.

## Independence

Zonk is not affiliated with Seeed, Scratch or Raspberry Pi. Name them only to say what Zonk works with, and never use their logos or colors as part of Zonk's.
