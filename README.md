![Zonk](brand/banners/readme-banner.png)

# Zonk

**Yell Zonk and everything runs!**

Zonk is block coding for real buttons, buzzers, lights and sensors on a Raspberry Pi. It's for 10 to 12 year olds and their teachers. Snap blocks together in a web browser, press ZONK!, and the things plugged into the Pi do what your blocks say.

> **Early development, not ready for classrooms.** The editor, the engine and the first three parts work, and Zonk can start with the Pi. There is no release to download yet.

## Why "Zonk"?

In the military, when a leader yells "Zonk!" during physical training, everyone takes off running. In Zonk you press the button and your code takes off.

The mascot is **Rev**, a running block with big eyes and teal sneakers. Rev stands beside the ZONK! button and runs while your project runs.

## How it will work

1. The Pi serves the editor as a web page. Open it on the Pi, or let other computers on your network in, with or without a class code.
2. Snap blocks together and press ZONK!. Your project runs on the Pi, not in the browser.
3. Turn on "Run when the Pi turns on" and a saved project starts by itself, with no screen or browser.

The first version is for a Raspberry Pi 4 with a Seeed Grove Base HAT.

A doorbell takes three blocks:

```text
when button [D16] pressed
  play note [E5] for [0.3] seconds on [D5]
  play note [C5] for [0.5] seconds on [D5]
```

## What it will do

- **Real parts:** a button with a light, a buzzer and a distance sensor, tried on a Pi. Blocks for an LED, a relay, touch, motion, light, moisture, sound, temperature and humidity sensors, a knob and two LCD screens are in too, still to try on a Pi.
- **Blocks like Scratch's:** events, loops, math, variables and messages, without the sprites.
- **Real types:** numbers, strings and booleans each have their own block shape, so a block only fits where its type belongs. Turning one into another takes a block, so nothing changes behind your back.
- **Functions:** name a group of blocks and use it like one block, with typed inputs and a value it can give back.
- **A real debugger:** add breakpoints from a block's menu, then pause, step one block at a time, step into, over and out of functions, and watch every variable, stack and call stack. Slow motion grays every block but the one running, and leaves a fading trail behind.
- **Music and Morse code:** draw a tune on a grid, or work out the dots and dashes while Zonk handles the timing.
- **Distance in cm or inches.**
- **No lost work:** projects save themselves, even if the network drops out, and earlier copies are kept.
- **Plain messages:** when something goes wrong, Zonk says what happened and what to try. The rest of the project keeps going.
- **Lessons built in:** the user guide, one lesson at a time, with its samples shown as real blocks, beside your blocks or in a tab of its own, with no internet needed.
- **No internet or accounts needed** once it's installed.

## Guides

These are drafts that describe the first version as planned.

- [User guide](docs/user-guide.md), for the kids who use Zonk. It's also in the editor, under **Lessons**
- [Teacher guide](docs/teacher-guide.md), for setting up and running lessons
- [Architecture](docs/architecture.md) and [blocks](docs/blocks.md), for people working on Zonk

## Working on Zonk

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

- Code: [GNU AGPL, version 3 or later](LICENSE).
- Lessons and guides: [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
- Fonts, and the Zonk name, logos and mascot, Rev: see [brand/NOTICE.md](brand/NOTICE.md).

Zonk is not affiliated with Seeed, Scratch or Raspberry Pi.
