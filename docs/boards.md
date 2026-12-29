# A board that hands out pins and buses

How a board could give Zonk its pins and buses, instead of one method for each kind of part, so that a new kind of part or a second board needs less code. How Zonk is built is in [architecture.md](architecture.md), and how a kind of part is described is in [drivers.md](drivers.md).

Status: proposed, not agreed. Nothing here is built. The follow-up issues under [Work items](#work-items) are filed once it is agreed.

## Why

`Board` in `crates/zonk-board/src/lib.rs` has one method for each kind of part: `output`, `input`, `tone`, `distance`, `analog`, `screen`, `climate`, `servo` and `strip`. A new kind of hardware adds a method in four places:

1. The `Board` trait.
2. `Hat` in `zonk-hat`.
3. The in-memory board.
4. `zonk test`.

Three planned parts each would: the brightness of a PWM light (#178), the buzzer on hardware PWM (#128) and the thermal camera. A second board would have to write all nine again, though most are the same code on other pins.

`zonk-hat` already has the smaller pieces inside it. The code for each part is written on them, and only `hardware.rs` touches the Pi. They are all `pub(crate)`, so nothing outside the crate can use them:

| Piece | In | What it is |
|---|---|---|
| `Pins`, `Line` | `gpio.rs` | A row of pins, and one pin taken from it: set it, read it, change its direction, wait for its next edge with the kernel's time |
| `I2c`, `I2cDevice`, `I2cOpen` | `bus.rs` | The bus, and one address on it, opened and kept |
| `Pwms`, `PwmLine` | `servo.rs` | The PWM channels, and one taken: a pulse this long every period |

## What stays the same

Nobody using Zonk sees a change.

- Module files, saved projects, the words of every block, what a run does and every error message stay as they are.
- Only `hardware.rs` touches the pins, and only the strip helper touches the Pi's memory.
- The engine and the drivers in `zonk-modules` stay independent of hardware. A driver still asks for a part by what it does, such as `board.tone(place)`.
- The stored copies of what every block does, and the tests on the in-memory board, pass unchanged at each step.
- Leases, and taking a wire that is in use being `SocketBusy`, stay as they are.

## The design

### Two layers

Today a board answers "give me a buzzer on this socket". The proposal splits that in two:

- **A board hands out lines.** It knows which pin, channel or address is behind each socket, and nothing about parts.
- **A part is written on lines.** The buzzer's code takes a digital line and makes notes. It doesn't know which board the line came from.

So a second board writes the first layer only, and a new part writes the second only.

### What a board hands out

Four things, which are the three pieces `zonk-hat` has now and the analog chip:

| Handed out | What it does | Today |
|---|---|---|
| A digital line | Set, read, change direction, wait for the next edge with the time the kernel saw it | `Line` |
| An analog channel | Read a level from 0 to 100 | Inside `Levels`, which reads the HAT's analog chip over I2C |
| An I2C device | Read a byte, read a word from a register, write bytes, at one address | `I2cDevice` |
| A PWM line | A pulse this long every period, or stop | `PwmLine` |

These move from `zonk-hat` into `zonk-board` as public traits. Their faults become `HardwareError`, which the board already uses, so `PinFault` and `PwmFault` stay inside `zonk-hat`.

An analog channel is its own thing, not "an I2C device", because how a board reads a level is its own business. The Base HAT asks a chip on the bus; another board might have a converter on SPI.

### Where the code for each part goes

A new crate, `zonk-parts`, holds the code for each part, written on the four lines. It has no hardware code, so it builds and is tested on any computer.

| Part | Moves to `zonk-parts` | Written on |
|---|---|---|
| Light, relay | `Light` | A digital line |
| Button, touch, motion | `Button`, with its debounce | A digital line |
| Buzzer | `Buzzer`, with its thread and deadlines | A digital line |
| Distance sensor | `Ranger`, `Rangers`, with the echo timing and the turn-taking | A digital line |
| DHT11 | `Dht`, with the counting of edges | A digital line |
| Analog sensors | `Levels`, the background reader that keeps the newest level | An analog channel |
| LCD screens | `Lcds`, with the setup steps and the backlight registers | Two I2C devices |
| Servo | `Servos`, `Arm` | A PWM line |

`Board` keeps the methods drivers call, such as `tone` and `distance`, so no driver changes. A real board stops implementing them itself:

- A new trait in `zonk-board`, `Lines`, is what a real board implements: hand out each of the four lines for a place, the table of sockets (#367), and the strip.
- `zonk-parts` has one type that wraps any `Lines` and implements `Board` on it, building each part from the lines. It is written once, for every board.

`zonk-parts` depends on `zonk-board`, and not the other way round.

The alternative is to take the nine methods out of `Board` and have each driver in `zonk-modules` build its part from lines. That is fewer layers, but it moves timing code next to block definitions and makes `zonk-modules` depend on the parts' threads. This design doesn't do that.

### What stays on the Pi only

- **`hardware.rs`:** the real pins through `gpiocdev`, the real bus through `/dev/i2c-1`, the real PWM through `/sys/class/pwm`. It implements the lines and nothing else.
- **The LED strip.** Its PWM-with-DMA timing needs the Pi's memory, which the Zonk service never gets, so it stays a helper service. A board hands out a strip as it does today, with `strip(place, leds)`. It is the one method of its kind that stays.
- **Timing that was proved on the Pi.** The distance sensor sends a 10 microsecond ping and times its echo, and the DHT11 sends 40 bits as pulses that the kernel times edge by edge. Both move with their parts, since they are written on a line's edges, but their limits were found on a real Pi 4 with the service at `Nice=-10`. Another board would have to prove them again, and the design doesn't promise they hold.

### The in-memory board

The tests must stay as simple as they are: `board.press("D5", true)`, `board.set_distance("D5", …)`, `board.told()`.

So the in-memory board keeps answering at the level of parts, not lines. It implements `Board` itself, as it does today, and has no lines. Tests of blocks and runs don't change.

The parts' own tests in `zonk-parts` use fake lines, as `zonk-hat`'s tests do now with `FakePins`, `FakeBus` and `FakePwms`. Those fakes move with the parts.

This means two ways to fake hardware, which is one more than a single design would have. It is the price of keeping every block and run test unchanged, and it is what the code does today.

### `zonk test`

`zonk test` asks the board for a part and tries it, so it needs no change for a part that is written on lines. A new kind of line, if one is ever added, is the only thing that would add to it.

## What a new part costs after this

| | Now | After |
|---|---|---|
| A part on lines a board has, such as a PWM light | A method on `Board`, in `Hat`, in the in-memory board and in `zonk test`, then the driver and module file | The part in `zonk-parts`, a method on `Board` written once on the lines, the same in the in-memory board, then the driver and module file |
| A second board | Nine methods, each a copy with other pins | The four lines and a table of sockets |
| A new kind of line, such as SPI | Not possible without changing every board | A new trait in `zonk-board`, which each board that has it implements |

The saving for one new part is small: `Hat` and `zonk test` are no longer touched. The saving for a second board is large. If no second board is ever wanted, most of this is not worth building, and only the PWM line needs to be shared, for #178 and #128.

## Work items

Each is one pull request with its own tests, filed in the "Device capabilities" milestone once this is agreed. The stored copies of what every block does must pass unchanged after each.

1. **Move the line traits into `zonk-board`** (S). `Line`, `I2cDevice` and `PwmLine` become public, with `HardwareError`. No behavior changes. Depends on #365.
2. **Add an analog channel** (S). A trait for reading one level, which `Levels` reads through. Depends on 1.
3. **Start `zonk-parts` with the parts on a digital line** (M). `Light`, `Button`, `Buzzer`, with their tests and fakes. Depends on 1.
4. **Move the distance sensor and the DHT11** (M). Their timing and their tests. Checked on the Pi, since this is the code most likely to break. Depends on 3.
5. **Move the analog reader, the screens and the servo** (M). Checked on the Pi. Depends on 2 and 3.
6. **Add `Lines` and the one `Board` written on it** (M). `Hat` shrinks to the lines and the strip. Depends on 4 and 5, and on #367 for the table of sockets.
7. **Write down how to add a board** (S). Beside the checklist for a new part in `architecture.md`. Depends on 6.

After these, #178 and #128 are parts on a PWM line.

## Questions left

- **Is a second board wanted?** This design is mostly for one. If the answer is no, do item 1 for the PWM line only and stop.
- **Does `zonk-parts` earn a crate of its own,** or should the parts stay in `zonk-hat` with the Pi's code behind a feature? A crate keeps the Pi's dependencies out of the parts' tests on Windows and macOS.
- **Should the in-memory board fake lines instead of parts?** It would test the parts' code in every block test, and make those tests slower and their set-up longer. This design says no.
- **Who checks the moved timing code on the Pi?** Items 4 and 5 need a person at the Pi with the distance sensor, the DHT11, a screen and a servo.
