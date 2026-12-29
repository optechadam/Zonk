![Zonk](brand/banners/readme-banner.png)

# Zonk

**Yell Zonk and everything runs!**

Zonk is block coding for real buttons, buzzers, lights and sensors on a Raspberry Pi. It's intended to be a learning language for kids and adults. Zonk attempts to be simple to pick up, while still allowing for more complex programming topics. Snap blocks together in a web browser, press ZONK!, and the things plugged into the Pi do what your blocks say.

> **Version 0.4.0, early development, not ready for classrooms.** Download it from [Releases](https://github.com/optechadam/Zonk/releases), and see [Install](#install).
>
> Until version 1.0, Zonk is under heavy development. Its architecture and design may change in ways that break what worked in an earlier version.

![The Zonk editor with a doorbell project, and the lesson on measuring distance open beside the blocks](docs/images/editor-lessons.png)

## Why "Zonk"?

In the military, when a leader yells "Zonk!" during physical training, everyone takes off running. In Zonk you press the button and your code takes off.

The mascot is **Rev**, a running block that's ready to cheer you on. Rev stands beside the ZONK! button and runs while your project runs.

## How it works

1. The Pi serves the editor as a web page. Open it on the Pi, or let other computers on your network in, with or without a class code.
2. Snap blocks together and press ZONK!. Your project runs on the Pi, not in the browser.
3. Turn on "Run when the Pi turns on" and a saved project starts by itself, with no screen or browser.

The first version is for a Raspberry Pi 4 with a Grove Base HAT and Grove parts from [Seeed Studio](https://www.seeedstudio.com/). Zonk has no affiliation with Seeed Studio; we just use their parts for solder-free learning. The [starter kit](docs/starter-kit.md) lists what to buy, with prices.

A doorbell takes three blocks:

```zonk
when button [D16] pressed
  play note [E5] for [0.3] seconds on [D5]
  play note [C5] for [0.5] seconds on [D5]
```

## Install

Zonk needs a Raspberry Pi 4 with the 64-bit Raspberry Pi OS based on Debian 13. Download `zonk_<version>_arm64.deb` from [Releases](https://github.com/optechadam/Zonk/releases), and check it against `SHA256SUMS` from the same release. Then, in a terminal on the Pi, in the folder with the package:

```sh
sha256sum --check --ignore-missing SHA256SUMS
sudo dpkg -i zonk_0.4.0_arm64.deb
```

It turns on I2C for the analog and I2C sockets, and adds two lines to `/boot/firmware/config.txt`: one keeps a buzzer on `D5` quiet while the Pi starts, and one lets a servo use the `PWM` socket. Restart the Pi once for those to work.

To update Zonk, install a newer package the same way. Projects and settings stay. An update starts Zonk's services again, except one that was turned off, which stays off. `sudo dpkg -r zonk` removes the program and leaves the projects in `/var/lib/zonk`. Installing it again later keeps a turned-off service off; `sudo dpkg --purge zonk` forgets that, and its settings in `/etc/zonk` too.

### Zonk runs as a service

The package installs Zonk as a systemd service called `zonk`. There's no program to open: it starts as soon as it's installed, and again every time the Pi turns on, before anyone logs in. It serves the editor on port 80 and runs the projects, so a project set to "Run when the Pi turns on" works with no screen or keyboard. If it ever stops, systemd starts it again, within a second at first. If it keeps stopping, systemd waits longer each time, up to 30 seconds. The wait is back to a second once the Pi restarts or Zonk is started by hand.

The service runs as its own user, `zonk`, which may use only the pins, I2C, the network and its own folder, `/var/lib/zonk`, where projects, checkpoints and logs are kept. A second service, `zonk-strip`, lights strips of LEDs such as the LED ring. Their timing needs the Pi's memory directly, so that small helper does it and the main service never gets that access. Its settings are in `/etc/zonk/zonk.toml`, and the Pi's name and class code in `zonk/settings.toml` on the boot partition. See the [teacher guide](docs/teacher-guide.md) for both.

| To | Run |
|---|---|
| See whether it's running | `systemctl status zonk` |
| Read what it says | `sudo journalctl -u zonk` |
| Read what the LED strip helper says | `sudo journalctl -u zonk-strip` |
| Restart it, after changing `/etc/zonk/zonk.toml` | `sudo systemctl restart zonk` |
| Stop it until the next start, to free the pins | `sudo systemctl stop zonk` |
| Turn it off, so it doesn't start with the Pi or after an update | `sudo systemctl disable --now zonk` |
| Turn it on again | `sudo systemctl enable --now zonk` |
| Check the parts plugged in, with the service stopped | `zonk test` |

If `/etc/zonk/zonk.toml` has a mistake in it, Zonk stops and isn't started again, because it would only stop again. `systemctl status zonk` says `failed`, and its last lines say what is wrong, such as `I can't read the settings in /etc/zonk/zonk.toml.` with the details under it. Fix the file, then run `sudo systemctl restart zonk`.

## What it does

- **Real parts:** a button with a light, a buzzer, an LED, a relay, a servo, LED rings and strips, two LCD screens, and sensors for distance, light, moisture, touch, motion, sound, temperature and humidity, plus a knob. Blocks such as "relay on?" tell you what a part is doing, and "read digital" and "read analog" read any socket, whatever is plugged in.
- **Sensor events:** "when light level > 50" starts a stack when a level crosses your number, with a choice of `>` or `<`. A level that wobbles near the line doesn't start it over and over.
- **Blocks like Scratch's:** events, loops, math, variables and messages, without the sprites.
- **Choices:** an "if" that grows "else if" and "else" parts with + and −, and a switch that picks a case by a number or a string.
- **Loops you can leave:** "repeat", "repeat while", "repeat until", "for" and "forever", and "stop this loop" to get out of the closest one.
- **Lists and for loops:** lists of numbers, strings or booleans, with their own block shape. "for" goes through a list with a variable set to each item, and "numbers from 0 to 19" counts. Positions count from 0, and a mistake such as an item that isn't there stops the stack with a message that says why.
- **Real types:** numbers, strings, booleans and lists each have their own block shape, so a block only fits where its type belongs. Turning one into another takes a block, so nothing changes behind your back.
- **Functions:** name a group of blocks and use it like one block, with typed inputs and a value it can give back.
- **A real debugger:** add breakpoints from a block's menu, then pause, step one block at a time, step into, over and out of functions, and watch every variable, stack and call stack. Slow motion grays every block but the one running, and leaves a fading trail behind.
- **Music and Morse code:** draw a tune on a grid, or work out the dots and dashes while Zonk handles the timing.
- **Distance in cm or inches.**
- **No lost work:** projects save themselves, even if the network drops out, and earlier copies are kept.
- **Plain messages:** when something goes wrong, Zonk says what happened and what to try. The rest of the project keeps going, and a stack stopped by an unplugged sensor starts again when the sensor answers.
- **Lessons built in:** the user guide, one lesson at a time, beside your blocks or in a tab of its own, with no internet needed. Its samples are drawn as the same blocks you use in the editor.
- **Lessons that point:** tap a part of the editor named in a lesson, such as **ZONK!** or **Functions**, and a ring shows where it is. Numbered directions go one step at a time with **Show me step by step**, ringing each part as you go. This works from the lessons tab too.
- **ZONK! turns into Stop** while a project runs, so the same button starts and stops it.
- **Several projects at once:** each one holds the sockets it uses, so two projects can't fight over a part. A project keeps running after its page closes, and has its own log to look back on.
- **Light and dark modes.**
- **No internet or accounts needed** once it's installed.

## For teachers

- **Your own lessons:** a teacher can add lessons of their own, in tabs, written as Markdown notes in a folder such as an [Obsidian](https://obsidian.md) vault and copied to the SD card. `zonk-lessons check`, for Windows, macOS and Linux, finds mistakes in them first. See [Pathways](docs/pathways.md).
- **No coding needed to teach it:** the [teacher guide](docs/teacher-guide.md) covers setting up and has a path of lesson ideas, from a doorbell to an alarm that starts with the Pi.
- **One Pi for each student,** each with its own name, such as `http://zonk-07.local`.
- **Locked down to start with:** only the Pi itself can open the editor until you let other computers in with one setting. A class code keeps classmates out of each other's projects.
- **Settings on the SD card:** the Pi's name and class code are in a file you can change from any computer, so a forgotten code is easy to fix.
- **A status page** shows every project running on a Pi and the sockets each one uses, lets you stop them, and lists anything to fix, such as a mistake in a settings file.
- **Start order** lists the projects that start with the Pi, says which ones won't start and why, and lets you take them off. If a project makes Zonk end twice within a minute, or three times within half an hour, Zonk starts without it.
- **Logs and the debugger** for helping a student who is stuck: look back at what happened, keep a copy, or step through the blocks together.
- **Deleted projects come back:** Zonk keeps the last 20.
- **Private:** projects and logs stay on the Pi, and students don't enter a name, email address or password.

## A look at the lessons

Each step of a lesson rings the part it talks about, here the **Functions** drawer:

![A lesson on functions in step-by-step mode, with a ring around the Functions drawer and Back and Next buttons under the steps](docs/images/lesson-steps.png)

In dark mode, with a ring around **ZONK!**:

![The editor in dark mode, with the doorbell lesson open and a ring around the ZONK! button](docs/images/lesson-ring-dark.png)

The lessons can also open in a tab of their own. Samples there are real blocks too:

![The make music lesson in its own tab, with a sample that plays three tunes in order](docs/images/lessons-page.png)

## Guides

- [User guide](docs/user-guide.md), for the kids who use Zonk. It's also in the editor, under **Lessons**
- [Teacher guide](docs/teacher-guide.md), for setting up and running lessons
- [Starter kit](docs/starter-kit.md), the Pi and Grove parts to buy, with prices
- [What's new](CHANGELOG.md), the changes in each version
- [Architecture](docs/architecture.md) and [blocks](docs/blocks.md), for people working on Zonk

## Working on Zonk

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

- Code: [GNU AGPL, version 3 or later](LICENSE).
- Lessons and guides, including the example pathway in `pathways/`: [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
- Fonts, and the Zonk name, logos and mascot, Rev: see [brand/NOTICE.md](brand/NOTICE.md).

Zonk is not affiliated with Seeed Studio, Scratch or Raspberry Pi.
