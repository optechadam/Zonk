# Zonk architecture

How Zonk is built and why. Block choices and behavior are in [blocks.md](blocks.md).

Status: second draft, revised after an adversarial review. The engine, module files, drivers for every part in [blocks.md](blocks.md), the web editor, starting with the Pi and the package are built. What has been tried on a Pi 4 is under [Tried on a Pi](#tried-on-a-pi). Claims marked **[test]** must be proven at the milestone named.

## Goals and limits

- Kids build in a web browser. Projects run on the Pi, with or without a browser.
- Each student has their own Pi, on a shared classroom network.
- Several projects can run at once.
- Kids never lose work.
- Daily use never needs a terminal. Works with no internet.
- Hardware: a Raspberry Pi 4 with a Seeed Grove Base HAT, using its digital, PWM, analog and I2C sockets.
- Later revisions, but designed for now: messages between Pis, and requests to web services.
- Not in scope: sprites, student accounts, use over the internet.

## Overview

```text
 Browser                                Raspberry Pi: one "zonk" process
+-----------------+   HTTP + WebSocket  +-------------------------------------+
| Blockly editor  | <-----------------> | web server ---- project store       |
| status, lessons |                     |     |                               |
+-----------------+                     | supervisor                          |
                                        |     |            |            |     |
                                        | project A    project B    project C |
                                        | (thread)     (thread)     (thread)  |
                                        |     \            |            /     |
                                        | board: sole owner of the pins       |
                                        | output, sensor and I2C threads      |
                                        +-------------------------------------+
```

The engine doesn't know whether a browser is connected. Running headless is the normal case and the editor is the addition.

## Platform

| Item | Choice |
|---|---|
| Computer | Raspberry Pi 4 |
| System | Raspberry Pi OS based on Debian 13 "Trixie", 64-bit |
| Build target | `aarch64-unknown-linux-gnu`, linked with `gcc-aarch64-linux-gnu`. The build machine's C library must not be newer than Trixie's 2.41 |
| GPIO | `gpiocdev`, finding the chip by its label rather than its number |
| Package | A `.deb`. Installed from a terminal now; a double-click installer later reuses it |

## Crates

| Crate | Contents | Must not depend on |
|---|---|---|
| `zonk-errors` | `ZonkError`, the one error type every crate passes on, the `Problem` trait every area's errors share, and the errors no one area owns, such as a command typed wrong | Any other Zonk crate |
| `zonk-util` | Small helpers over the standard library that every crate shares: writing a whole file through a power cut, a lock that still works after a thread crashed, and a note in the log for a failure Zonk carries on from | Any other Zonk crate |
| `zonk-drawers` | The drawers of blocks in the editor, `Drawer`: which there are, in order, and their names. The engine sorts blocks into them and `zonk-brand` colors them | Any other Zonk crate |
| `zonk-engine` | Values, project format, compiler, scheduler, the `Devices` trait. Takes the list of drawers from `zonk-drawers` and passes it on as `zonk_engine::Drawer` | GPIO, the web, the clock |
| `zonk-modules` | Reads and checks module files; produces block definitions; one driver for each type of signal, which reads its settings, says what its blocks can do, and connects the part through the board's traits | GPIO, the web, the runner |
| `zonk-board` | Board and signal traits; in-memory board for automated tests | GPIO, the web |
| `zonk-hat` | Base HAT drivers | The web, the engine |
| `zonk-store` | Projects, checkpoints, the trash and logs on disk | The web, the engine |
| `zonk-runner` | Runs projects at once, each on its own thread; leases; what is running now; the recorder, which writes what happens into each project's log; holding a project's connected parts while it runs | GPIO, the web |
| `zonk-wire` | What a running project is doing now, and what the API takes and sends, as the JSON pages get: the types and serde, no I/O | Any other Zonk crate |
| `zonk-blocks` | Every block and drawer in the form the editor reads, and the reader of blocks written as text, as the guides and lessons write them | GPIO, the web, the runner |
| `zonk-app` | What Zonk does with projects for whoever is using it: open, save, run, stop, checkpoints, the trash, editing by one page at a time, and what starts with the Pi | GPIO, the web: no axum and no server of its own |
| `zonk-pathways` | Reads teachers' pathways from a folder or zip, within their limits, checks them and turns their markdown into lessons, with the one markdown walk the guide's lessons use too; the check that `zonk lessons check` and `zonk-lessons check` share | GPIO, the web: no axum and no tokio, so a teacher's computer and a class server can read pathways. `just lessons-alone` checks it for `zonk-lessons` |
| `zonk-web` | Web server, class code, editor files, the guide's lessons and the pathways as pages get them. Its `Site` holds the app and adds what only pages need | GPIO, the engine outside its tests: it runs projects through `zonk-app` |
| `zonk` | Startup, settings, command line | |
| `zonk-lessons` | A program for a teacher's own computer that checks a pathway, `zonk-lessons check`, as `zonk lessons check` does on a Pi: both call the same check in `zonk-pathways`, so they take the same options and say the same lines. Builds for Windows, macOS and Linux | GPIO, `zonk-hat`, the web |
| `zonk-pi-test` | A program for another computer that checks a build on a real Pi: it runs each check in `checks/` through the same requests as the editor, compares what Zonk printed and showed, asks a person what the part did, and removes its own projects. Not in the Pi's package | Every Zonk crate but `zonk-errors` and `zonk-wire`, outside its tests |
| `zonk-brand` | Makes `brand/tokens.css` and `brand/blockly-theme.js` from `brand/tokens.json`, run with `just tokens`. Gives every drawer its colors, so a new drawer doesn't build until it has them | Any other Zonk crate but `zonk-drawers`. `just brand-alone` checks it doesn't build the engine |

A crate is created at the milestone that needs it. Editor files live in `web/`, Blockly in `web/vendor/blockly/` and built-in modules in `modules/`. All are embedded in the program.

Every crate but `zonk-hat` and `zonk` builds and passes its tests on Windows and macOS too, checked in CI with `just test-anywhere`.

## Errors

Every failure is a `ZonkError`, which holds one area's error with its typed fields (see [Errors by area](#errors-by-area)). Each error has two faces:

| Part | For | Example |
|---|---|---|
| Message | The kid | I can't hear the distance sensor on D22. Is it plugged in? |
| Code and detail | The log | `sensor_no_echo socket=D22 pin=22 misses=3` |

- A message says what happened, then what to try, in plain words. It never blames the kid.
- The place it happened (project, script, block, socket) is attached once, where the engine or web server catches it.
- The browser gets the code, message, block and socket. It never gets the detail.
- A test goes through every error of every area and checks that its message exists, is short and contains no technical words from a banned list.

### Errors by area

Built. Before it, `ZonkError` was one enum of 77 errors in `zonk-errors`, below every other crate. That caused three problems:

- Every crate depends on it and every feature edits it, so a new error rebuilds everything.
- It can't name the other crates' types, so their values become strings: `WrongType` holds the names of types, not the engine's `Type`.
- It derives `Clone` and `Eq`, which an `io::Error` can't, so a failed write keeps only its text, not its cause.

The plan keeps `ZonkError` as the one type every crate shares and passes on, and moves each error into the crate whose area it belongs to.

**One trait for every error.** `zonk-errors` defines a trait, `Problem`, with what any error must say:

| Method | Gives |
|---|---|
| `code()` | The code, such as `sensor_no_echo`, for the log and the browser. Pages look for some codes, such as `not_logged_in`, so codes never change. |
| `message()` | The message for the kid |
| `kind()` | What kind of failure it is: a mistake to fix, something missing, a clash, a login needed, a locked Pi, too many tries, or a failure on the Pi. The web server turns each kind into its HTTP status with one match. A failure on the Pi becomes a 500. |

Its `Display` text stays the log text, `code key=value …`, and `source()` gives the cause.

**`ZonkError` holds one error from one area.** It is `ZonkError(Arc<dyn Problem>)`. Sharing it is cheap, since many pages and threads see the same error, and the area's error inside it keeps its typed fields and its cause. Any `Problem` turns into a `ZonkError` with `?`.

**Each area's errors live in the crate that owns them:**

| Area | Type | Crate | Errors |
|---|---|---|---|
| Hardware | `HardwareError` | `zonk-board` | 15: sockets, pins, sensors, the bus, the screen, PWM, a socket of the wrong kind, a strip of LEDs and an LED it doesn't have |
| Modules | `ModuleError` | `zonk-modules` | A module file that can't be read, with what is wrong as typed values, not text |
| Blocks | `BlockError` | `zonk-engine` | 28: empty slots, types, functions, tunes, dividing by zero. It holds the engine's own `Type` |
| Storage | `StoreError` | `zonk-store` | 13: missing projects and checkpoints, names, a full or failing card, with the `io::Error` as its cause, and no random numbers for a new project's ID or the login secret |
| Running | `RunError` | `zonk-runner` | 4: leased sockets, too many running, a run that broke, with why as its cause, and a log writer that couldn't start as Zonk starts |
| Web | `WebError` | `zonk-web` | 10: logging in, the class code, requests the editor would never send, a request whose code crashed, the editor's port, and a pathway, picture or starter project a page asked for that isn't there |
| Pathways | `PathwayError` | `zonk-pathways` | 4: a pathways folder that can't be looked in, a pathway that can't be read, something in one that didn't read as meant, and two pathways with the same lesson addresses |
| Program | `ProgramError` | `zonk` | 5: settings, the Pi's name, Ctrl+C, asking for a password, an output left on after `zonk run` |
| Pi test | `PiTestError` | `zonk-pi-test` | 11: checks that can't be read, a Pi that can't be reached, isn't Zonk, is locked or says no, a class code that can't be asked for, Ctrl+C, and checks that didn't pass |
| Shared | `ProjectError`, `Internal` and `CommandError` | `zonk-errors` | 7: a project file that can't be read or is too big, which the store and the engine both find, the engine's reader crashing while it reads one, a mistake in Zonk itself, and what `zonk`, `zonk-lessons` and `zonk-pi-test` share: a command typed wrong, a terminal that can't be written to, and a pathway with problems. The small pieces those three programs share sit beside it, in `zonk_errors::command` |

**Which type a function returns.** A function returns its own area's error when nothing else can fail in it: the compiler returns `BlockError`, checkpoints and the log `StoreError`, and the board traits `HardwareError`. It returns `ZonkError` when it passes on failures from several areas: a running script, the runner, the web server, the command line, the store's calls that also read projects, and `Screen::show`, which can also find a mistake inside Zonk in the line it is given.

**Looking for one error.** Code that must act on one particular error asks for its area's type: `error.downcast_ref::<StoreError>()`. This is rare; today it happens in a few places, such as a log line for a deleted project and the warning when a start clashes. Inside an area, matches stay exhaustive.

**Comparing errors.** Area errors derive `PartialEq` where their fields allow, so most tests compare them directly. An error that holds a cause is compared with `matches!`. Two `ZonkError`s are equal when their codes and log text are; a test that looks for one error asks for the area error inside it with `downcast_ref`.

**Tests.** Each area lists every one of its errors in `every_error`, with the macro that fails to compile when one is left out, and checks them with `check_every`. Each crate shares its list behind its `test-fixtures` feature. A test in `zonk`, which sees every crate, gathers every area's list and checks them all together: codes are unique across every area and lowercase, each code starts its log text, and messages are short and plain.

**How it was moved.** During the move, `ZonkError` stayed an enum with one more variant, `Area(Arc<dyn Problem>)`. Each pull request moved one area's errors out of the enum into its own type, keeping every message, code and status. Once the last area had moved, the enum became the struct above.

**Other ways considered:**

- Area enums inside `zonk-errors`, wrapped by a `ZonkError` enum. This groups the errors, but the fields stay strings and every new error still rebuilds everything.
- Each crate's errors, with `ZonkError` as an enum of them all in a crate above the store and the runner. Every match would stay exhaustive, but crates below that one couldn't return `ZonkError`, and the switch would have to happen in one step.

### Words people read

Errors aren't the only sentences that come from Rust. A run says when it starts, stops and finishes, the console notes where a servo went, and `zonk run`, `zonk serve` and `zonk help` print lines of their own. Keeping them in one place makes it possible to check the voice of all of them, and to translate them later.

- **Errors** stay in each area's `error.rs`, behind `Problem::message()`, beside their codes.
- **Block words and tooltips** stay with their blocks: the catalog and `block_words.rs` in `zonk-engine`, and each module file. `zonk-blocks` only draws them, so the blocks can be listed in words without the web server. Each belongs to one block, and the block tests check them.
- **Every other sentence** comes from the `words` module in `zonk-errors`. That covers what a run says when it starts, stops, finishes or gets a sensor back, notes in the console, what `zonk run`, `zonk serve` and `zonk test` print, and the command-line hints and `zonk help`.
- **What `zonk-pi-test` says** is in its own `words` module, written and checked the same way. The program on the Pi never says those sentences, so it doesn't carry them.
- The pages' own text, in `web/editor/`, isn't covered here.

**How a sentence is written.** Each one is a `const` if it takes no values, or a function that takes its values as named arguments and gives back the whole sentence: `words::answers_again(part)`. A call site never builds a sentence with `format!`. It may put whole sentences one after another, as `zonk help` does with its lines.

**Checks.** `words::every()` gives back every sentence, filled in with sample values, and a test checks them by the same rules as error messages: short, in sentence case, with no technical words and no exclamation mark except in ZONK!.

**Translating later.** The bodies of the `words` functions and of each `message()` would become lookups by language. No call site would change.

**The cost.** `zonk-errors` is the crate every other crate uses, so changing a sentence rebuilds them all. Sentences change rarely, and one place to read them all is worth it.

**Where the servo's note is.** A part's driver says what the console notes when a number goes past an end, so the driver names the sentence and `words` holds it.

## Engine

### From blocks to program

Pressing ZONK! sends Blockly's saved JSON. Rust compiles it to a flat list of instructions before anything runs, so a bad project fails with a clear message instead of halfway through.

1. Check size and nesting with a scan that uses no recursion.
2. Parse, then flatten.
3. Keep only stacks that start with an event block. Loose blocks are ignored and disabled blocks are skipped.
4. Check every block type, field and input. A missing or `null` number is an error on that block.
5. Check types: each input gets a value of the type it takes, and each variable holds only its own type. A mistake is an error on the block that doesn't fit.
6. Check sockets: each exists, suits its module, and is used by only one module in the project.
7. If nothing can start, say "Add a 'when started' block so I know where to begin."

Each instruction keeps its Blockly block ID for highlighting and errors.

**Nesting.** Blockly nests each block inside the one above it. The JSON reader's default limit of 128 levels rejects stacks of about 62 blocks, or 42 inside loops, and removing the limit overflowed a 2 MB thread stack at 1,000 blocks in a debug build. So our scan counts JSON levels, and parsing runs on a thread with a stack sized for our limit. A test parses a project at exactly the limit in a debug build.

### Values

A value is a number (`f64`), a string, a boolean, or a list of one of those, and its type never changes. Each variable has a type, saved with it in the project, and starts at 0, an empty string, false or an empty list. A list holds items of one type, at most 1,000 of them, and is copied whenever it is put somewhere, so two variables never share one. Variables saved without a type are numbers. Nothing changes type without a block, and a string is at most 10,000 letters. The compiler checks types before anything runs, so a running script never meets a value of the wrong type. [types.md](types.md) has the design, and [lists.md](lists.md) the design for lists and the "for" loop; conversions, comparisons and allowed ranges are in [blocks.md](blocks.md).

### Scheduling

Each running project has its own thread. Inside a project, scripts take turns on that thread, so their order is predictable and they can share variables safely. A script is a saved position plus a stack of loop and call frames.

- A script runs until it waits, finishes a loop pass, or has run 200 instructions. Then the next one gets a turn.
- Time is divided into 10 ms ticks. All projects together get 4,000 instructions per tick, and one project at most 2,000.
- Starting a script costs 10 instructions, and any one script starts at most once per tick. This keeps broadcast loops inside the budget.
- When the budget is spent, the project sleeps until the next tick, even if something is due sooner. Otherwise it sleeps until the next deadline, command or device event.
- At each tick, scripts whose waits are due go first.
- Target: ten tight `forever` loops in one project use under 25% of one core. Measured: about 3%.

Counting instructions instead of time makes tests repeatable.

**Loops.** "repeat while" and "repeat until" are one block, `zonk_repeat_while_until`, with a `MODE` choice; both check before each pass. "stop this loop" compiles to a jump past the closest loop around it, found while compiling, and a repeat's jump also drops its count. Outside a loop, including in a function whose loop is only around the block that uses it, it is a `stop_loop_outside` error. A `forever` that contains one, not inside an inner loop, can reach the blocks under it, so the check that a function always returns doesn't count such a forever as an end.

**Switch.** A switch's value is worked out once, then one `Switch` step looks it up in the switch's table of cases, kept in the program beside its steps, and goes to the first step of the matching case's blocks, or of the default's. Each case's blocks end with a jump past the default's, so only one case runs. Its saved block has a field `CASEn` with each case's value and a slot `DOn` for its blocks, counting from 0, and `DEFAULT`; the engine counts the cases from the fields and doesn't need the block's saved shape. A case of the wrong type, two equal cases, or a switch on a boolean are errors before the run. A switch only counts as an end for the check that a function always returns when it has a default and every case returns.

**If chains.** One "if" block holds "if", any number of "else if" and an optional "else". Its first part keeps the slots `CONDITION` and `DO` that "if" always had; each "else if" adds `CONDITION1` and `DO1`, and so on, and `ELSE` holds the else's blocks. Each condition is checked in turn with a `JumpIfFalse` to the next part, and each part's blocks end with a jump past the rest, so later conditions aren't checked once one is true. An empty condition counts as false, as an empty "if" always did; an "else if" with nothing in it saves no slot, so the engine counts the parts from the highest numbered slot. A chain counts as an end for the check that a function always returns only when it has an else and every part returns.

**Blocks that grow.** `grow.js` gives a block a "−" and a "+" button on its last row, in the color of the block's words. Each is drawn small, on a row only 28 pixels tall, and its 44-pixel target reaches past the row into the block's padding. "+" adds a middle part, such as a case or an "else if", above the end part if there is one, and "−" takes off the last middle part, down to the parts the block always has. The end part, such as the switch's default or the "if"'s else, is never needed: a button with words, such as "+ else", sits beside "−" and "+" while the block has none, and once it is there its own row has a "−" that takes off only the end part. The block saves how many it has in its extra state, and each press is one undoable change. Blocks inside a part that is taken off are unplugged, not deleted, and undo puts them back.

**Functions.** Each function that something uses is compiled once, after the stacks, as its own run of steps ending in a return; functions nothing uses are ignored like loose blocks. A call step pushes a frame holding the step to come back to, a copy of each input and how many loops were counting, then jumps to the function. A return pops the frame, drops any loops started inside the function, and pushes the answer, or the starting value of its type if there is none. At most 100 frames fit in one stack, so a function that uses itself forever stops that stack with a message instead of running out of memory. A function that gives something back is checked before the run to always reach a return. [functions.md](functions.md) has the design.

**Waits are deadlines.** A wait that follows another wait or note counts from when the last one was due, so small delays don't add up and songs keep time. If a script is more than 50 ms late, it counts from now.

**Broadcast and wait** ends when every script it started has finished or been restarted by someone else.

**Stopping.** Commands are checked between turns. Target: silent and dark within 50 ms of the Pi receiving Stop **[test: milestones 2 and 3]**.

### Devices

The engine sees named commands, never pins:

```rust
pub trait Devices {
    /// Sends an output one of the commands its driver declares, such as `set` with `true` or
    /// `tone` with 440. Never waits.
    fn act(&mut self, device: DeviceId, act: Act) -> Result<(), ZonkError>;
    /// The newest reading. Never waits.
    fn read(&mut self, device: DeviceId) -> Result<Reading, ZonkError>;
    /// Turns this project's outputs off and waits, up to a limit, until that is certain.
    fn all_safe(&mut self) -> Result<(), ZonkError>;
}
```

The engine itself remembers which note or flash is the newest on each output, so an old one's end can't cut off a newer one. It undoes an output with the command its driver names for that, such as `quiet` for a buzzer or `relax` for a servo, so it needs no list of kinds of part.

The caller also says what time it is, and so is the network (see [Network messages](#network-messages-later-revision)). A stage for sprites would be another set of actions.

`Reading` includes "not ready yet". A script that reads a sensor before its first reading waits for it, up to a limit set by the sensor type.

**Sound.** The newest sound on a buzzer wins. A note's end stops only that note. A script that is stopped or restarted ends its own note. Each note is silent for its last 25 ms, or a fifth of its length if shorter, so repeated notes sound separate.

**Tunes and Morse code** become a list of timed steps when the project is compiled. The engine plays the list with the same chained deadlines as separate notes, so they stay in time, other scripts keep running, and Stop works in the middle. A tempo change applies from the next note. Morse code uses the same list for a buzzer and a light.

Tunes belong to the project and are saved inside Blockly's `workspace`, under their own name. They are part of autosave and checkpoints, and changing one can be undone like any other edit.

### When something fails while running

- An error stops the script it happened in. Others continue.
- If a sensor caused it, the script starts again from the top once the sensor answers, and sensor events work again. A bumped cable must not end a project that runs by itself.
- It shows on the block and status page, and goes in the project's log.

## Running projects

Several projects can run at once. Each one owns what it uses, through a lease.

### Leases

Pressing ZONK! reserves every socket and module the project's blocks use, sensors included. The project owns them until it finishes or is stopped.

- **All or nothing.** A project gets everything it needs at the start or doesn't start at all. Two projects can never each hold half of what the other needs.
- **A clash is explained.** "Motion alarm is using the distance sensor on D22. Stop it first, or use another socket." The message has a button to stop that project.
- **The run holds the lease, not the page.** Closing a browser doesn't release anything.
- **Leases always end:** when the project finishes, is stopped or fails, after its outputs are confirmed safe. They live only in memory, so a restart of Zonk starts with none.
- **What is leased:** each digital, PWM and analog socket, and each I2C module by its address. The I2C bus itself is shared, so a screen and a temperature sensor can belong to different projects.
- Pressing ZONK! on a running project restarts it. It keeps its leases, and asks only for what is new.
- Two modules on one socket inside the same project is a mistake in the project, and is reported before any lease is asked for.

### Starting, finishing and stopping

| Situation | What happens |
|---|---|
| ZONK! on a project | It runs alongside any others, if its leases are free |
| Its scripts end but a light or tone is still on | Still running, shown as "keeping things on", until Stop |
| Its scripts end, nothing is on, and no event blocks are waiting | Finished |
| Stop | Stops that run only. It names the run, so a second press or an old page does nothing |
| Stop everything | Stops all projects |
| The page closes or loses its connection | The project keeps running |
| Its blocks are changed so they do something else | Stopped, saying "Stopped, because the blocks changed." |
| The Pi restarts | Only projects switched on for "Run when the Pi turns on" start again |

- Variables, messages, the timer and "stop all" belong to one project. Projects can't see each other's.
- At most 8 projects run at once.

### Coming back to a running project

The page is a remote control. Opening it again, on the same computer or another, shows what is really happening on the Pi.

- Every page shows the running projects, what each one is using, and a Stop button for each.
- Opening a running project brings back its highlighting, live readings and any errors since it started.
- Live readings come ready to show: each part's label, value and unit, worked out on the Pi from the readings its driver declares. Distances are in centimeters and inches, and temperatures in °C and °F. The page shows what it is sent, so a new sensor needs no JavaScript.
- The Pi only ever runs what the blocks say. After each save of a running project, it reads the saved blocks and compares the program they make with the one that runs. If they differ, or the blocks can't run, it stops the run, and the page says "Stopped, because the blocks changed." Blocks that were only moved make the same program, so the run goes on. While a project runs, the page sends each change at once instead of a moment later, so it stops right after the change.
- A project that started with the Pi runs the version last run with ZONK!. If the saved blocks are newer, the editor says "The Pi is running an earlier version. Press ZONK! to update it." Highlighting shows only on blocks that still exist.
- A page that loses its connection says so and reconnects by itself. The page and Pi exchange a ping every 3 seconds, because a lost Wi-Fi connection gives no signal.
- Each update names the project the page asked about. Without that, a page that had just reconnected would take "you haven't told me yet" for "deleted".
- Not built yet: live readings when nothing is running, for the sensors in the open project. They won't need a lease, and they'll give way if a project wants the socket for something else.

### Starting with the Pi

Zonk always starts with the Pi. It then starts each project whose "Run when the Pi turns on" switch is on.

- It starts **the version last run with ZONK!**, not a half-finished edit. The editor says so beside the switch.
- Projects take their leases in the start order: the order their switches were turned on, unless it was changed in **Start order**. One that can't get its leases is skipped, and the status page and its log say why. Turning a switch on, pressing ZONK! on a project that starts with the Pi, and the **Start order** list all check this in advance, from the version each project last ran.
- Turning the switch on warns if a project that starts sooner uses the same things, or if this one was never run.
- The projects start once the editor can be opened, so there is always a way to stop them.

## Never losing work

There is no unsaved state for a kid to lose. Autosave keeps the latest blocks; checkpoints keep earlier ones.

**Autosave**

- A change is kept in the browser a third of a second after the last change, and at once when ZONK! is pressed or the page closes. It is sent to the Pi two seconds after the last change. The editor shows "Saved" or "Saving".
- If the Pi or Wi-Fi drops out, the browser's copy is sent when the connection returns.
- If the Pi answers a save with an error, the editor shows "Not saved yet" and the Pi's message over the blocks until a save works. A project too big to save waits for the next change, or for ZONK!, as the same blocks would be refused again. For other errors it tries again, waiting longer each time, up to a minute. The browser's copy stays meanwhile.
- Changes a closed page left in the browser are sent when the project opens again. If the Pi can't be reached, the project doesn't open, and they stay. If the Pi refuses them as too big, the project opens as the Pi has it, the browser's copy is dropped so it isn't sent on every open, and a message over the blocks says the last changes weren't saved and why.

**Checkpoints** are full copies of a project that a kid can go back to. One is made:

- each time ZONK! is pressed
- every 10 minutes while blocks are changing
- when the kid presses "Save a checkpoint", with an optional name
- before anything that replaces or removes blocks: going back, taking over or deleting

A copy identical to the last one is skipped. The newest 20 automatic checkpoints and up to 20 named ones are kept. Going back makes a checkpoint first, so it can be undone. If the project is running and the old blocks do something else, the run stops, as it does for any change to the blocks.

**Two pages, one project.** The first page edits. Another sees "This project is open somewhere else" and can look or take over. If both changed it while disconnected, the older edit becomes a checkpoint, so neither is lost. A page that is only looking may do anything that leaves the project's blocks, name and "Run when the Pi turns on" switch as they are. So it can't save, rename, go back to a checkpoint, delete or flip the switch, which is disabled there, and the Pi refuses each of them from it the same way, in `App::check_editor`. It can run and stop the project, because a project keeps running after its page closes and any page may start or stop it; ZONK! marks the saved version, which only the editing page can change, as the one to start with. It can also make a checkpoint, which only adds a copy, duplicate the project and save it to a file. The start order belongs to no single project, so any page may change it.

**Deleting** moves a project to a trash that keeps the last 20. It counts projects rather than days because the Pi's clock can be wrong. A project comes back from the trash only after the same checks as opening one: it must have the ID its folder is named for, and a project from a newer Zonk stays in the trash, as writing it back would lose what that Zonk added.

**Power cuts.** Each save writes a new file, flushes it, then renames it. At worst, the last few seconds are missing on the Pi, and the browser still has them. The copy of the teacher's settings, the login secret and the Pi's name are written the same way, by one writer in `zonk-util`.

**Damaged projects.** A project file that is missing, or isn't a project, comes back from the newest checkpoint. Lost blocks come from the newest checkpoint of the project's own, not from blocks another page tried to save and was turned down with, unless those are all there is. The damaged file is kept beside it, and is never written over. The checkpoint doesn't say whether the project started with the Pi, so its "Run when the Pi turns on" switch is off until it's switched on again. A file that can't be read for any other reason, such as a card that fails for a moment, is left as it is. The status page names it, and it comes back at the first restart where it can be read.

**Low space.** The oldest automatic checkpoints go first. Saving the current blocks always takes priority. The checkpoint each project starts with when the Pi turns on is never removed, and neither is the one ZONK! has just made while it is being named as the new one to start with; if no room is left, the Pi keeps starting with the version from before.

### Opening a project safely

Autosave must never save a damaged copy. Tested in Blockly 13.5.1: one unknown block makes it drop the rest of that stack and every later stack, and a socket that isn't on the list silently changes to another.

- Before loading, the editor scans the saved blocks. An unknown block gets a placeholder built from its own fields and inputs, so it is kept exactly. An unknown socket is added to the dropdown and marked.
- After loading, the number and types of blocks must match the file. If they don't, the project opens read-only and autosave stays off.
- A project with placeholders can be edited but not run, and the message names the missing module.

### Files

```text
/var/lib/zonk/projects/<id>/
    settings.json       its name and its switches
    blocks.json         latest blocks
    checkpoints/        earlier copies
    log.jsonl           what happened when it ran
```

`settings.json`, which is small and is all that renaming, a switch, the start order or pressing ZONK! writes:

```json
{
  "format": 2,
  "id": "6f1c0a52...",
  "name": "Motion alarm",
  "start_with_pi": false,
  "start_place": 0,
  "last_run": 3
}
```

`blocks.json`, which is all that saving the blocks writes:

```json
{
  "revision": 7,
  "changed": { "time": 1766700000, "sure": true },
  "workspace": { "blocks": {}, "variables": [] }
}
```

- Nothing is in both files, and each is written whole, so a stop between two writes leaves a project that opens.
- In format 1 a project was one file, `project.json`. It still opens, and is written as two files the first time it changes: the blocks, then the settings, then the old file is removed. Until the settings are written, the old file is the one that is read.
- If one file is damaged or gone, the other is kept and a checkpoint stands in: for the blocks, the newest one that isn't kept from another page (if there is one), and for the name, the newest of any kind. The damaged file is kept beside it as `settings.damaged.json` or `blocks.damaged.json`.
- `workspace` is exactly what Blockly saved.
- A file with a newer `format` opens read-only with "This project was made with a newer Zonk."
- Names are unique, ignoring capitals.
- The store makes one change at a time. Its locks, in order: one for each project's log file, held while lines are added to it or it is read; `unsaved` for log lines not yet written; `known` for each change while it is written; and `listed` for the copy of the project list that pages read ten times a second. A thread that needs more than one takes them in that order, so two threads can never wait on each other. `unsaved` and `listed` are only held for a moment, never while the card writes. A log line stays in `unsaved` until it is in the file, so a page reading the log finds each line once; only a page reading the log being written waits for that write.

## Network messages (later revision)

Projects on different Pis can send each other messages, for two-player games, a doorbell across the room or one Pi's sensor driving another's lights. The network is a first-class part of the engine, like devices and the clock, so adding it later changes no existing project. Documents and blocks say "network message", because "socket" already means a place to plug something in.

```rust
pub trait Network {
    /// Queues a message. Never blocks and never fails the script.
    fn send(&mut self, to: Recipient, message: NetworkMessage);
    /// The next message that has arrived for this project, if any.
    fn next(&mut self) -> Option<NetworkMessage>;
}
```

First version:

- **Who:** another Pi by name, or every Pi on the same team. Pis find each other on the local network; a name can also be typed in.
- **What:** a message name and one value, which is a number or text.
- **Event:** "when I get [message] from the network" starts scripts under the same rules as "when I receive". It is a separate block, so a classmate can't set off a project's own messages by accident.
- **Delivery:** best effort, in order from each sender. If a Pi can't be reached, the script carries on and the project's log says so.
- **Off by default.** Each project has a switch, and the Pis must share a team code. Messages are signed with it, so others on the network can't fake one.
- **Harmless by design:** a message only starts event blocks. It can't run, stop, open or change a project, or touch a pin directly.
- **Limits:** 10 messages a second each way for each project, 200 characters each. Starting scripts this way uses the normal instruction budget.

**Protocol.** One small JSON message at a time over a WebSocket, on the same port as the editor:

```json
{ "zonk": 1, "from": "zonk-07", "name": "doorbell", "value": 3, "number": 42, "signature": "..." }
```

`zonk` is the protocol version. `number` goes up with each message, so repeated or replayed ones are ignored. The signature is made with the team code. Any program that knows the team code can speak it, so a laptop or another device can join in.

A test connects two engines through an in-memory network, including lost and repeated messages.

## Web requests (later revision)

A project can ask a web service for something, such as the weather or the position of the space station, and use the answer. This is the one feature that needs internet. Everything else keeps working without it.

- **Blocks:** "get [web address]", "[name] from the web answer" and "send [value] to [web address]". Answers are read as JSON or plain text, by name, such as `main.temp`.
- **Waiting:** the script waits up to 10 seconds. Other scripts carry on. If it fails, the script stops with a message such as "I couldn't reach that website. Is the Pi online?"
- **Off by default.** A teacher lists the allowed websites in `settings.toml`. Addresses inside the school network, including other Pis, are refused even if a website redirects to them.
- **Limits:** one request a second for each project, and answers up to 100 KB.
- **Keys and passwords** that a service needs are stored in the Pi's settings and used by name. They never appear in blocks, project files, checkpoints or logs.
- **Clock:** secure websites need the right time. The Pi 4 has no clock battery, so requests wait until the Pi has set its clock from the network.

It sits behind its own trait, like the network, so tests use made-up answers.

## Project logs

Each project has its own log, readable and downloadable from the editor after the fact. In the editor it opens in a window, and new lines appear in it while it is open.

- It records: started, and whether by ZONK! or by the Pi turning on; stopped, and why; every error with its code, detail, block and socket; sensors lost and found; and text from the "log" block.
- A started or stopped line also keeps who asked, in its detail, which the downloaded log shows: a page, by the name it gave itself, a request that named no page, Zonk itself, or the terminal. The editor's pages name themselves in an `x-zonk-page` header. A page's name is a `PageId`: 1 to 64 letters, digits, `-` and `_`, and anything else is refused.
- Each line has the time since the project started, plus the date and time, marked if the clock hasn't been set. The Pi 4 has no clock battery.
- Errors are written at once, everything else within 5 seconds, to spare the SD card. Until then the lines are kept in memory, and the editor's log shows them already.
- Live updates carry how many lines each project's log has had, so an open log window asks for the log again when that changes, at most four times a second.
- A log is at most 1 MB, plus one older file. The "log" block is limited to 10 lines a second.
- Zonk's own messages go to the system log.

### The run console

What "print" writes goes to the run console, a panel under the blocks. It is never written to disk. While a project is open the console is there, closed to a bar with its title until it is opened. Its title opens and closes it, and its top edge is a grip for its height. Until someone opens or closes it in this browser, it opens by itself the first time a run prints. The page keeps its height and whether it is open.

- Each run keeps its newest 100 printed lines and a count of every line, in what live updates carry. A page adds the lines it hasn't shown yet, and keeps at most 1,000.
- Each run starts with an empty console. The last run's lines stay until the next one starts.
- "print" is limited to 50 lines a second. Past that, one line says some were left out. A question from "ask", and the line saying an answer isn't a number, are always printed and aren't counted: a stack waits for a person after each one, so they can't flood the console.
- `zonk run` runs the file through the same runner as the editor, so it has the same leases, the same recovery from a crashed thread and the same words. It writes each event in the terminal as `zonk_runner::watch` gives it: printed lines as they are, log lines set in a little, and a problem with a second line for its block and details. When the blocks are done but a part is still on, such as a servo holding its angle or a light left lit, the run goes on until Ctrl+C, as it does in the editor while the tag says Still on. `zonk run` then says "Your blocks are done, but something is still on. Press Ctrl+C to stop it.", once each time the run starts keeping things on. The run tells it as an event of its own, after the lines that came before it; the log never keeps it. If something can't be turned off at the end, it says so and fails with "Something may still be on. Try: zonk all-off".

**Ask.** "ask" and "ask for a number" are value blocks, like Python's `input()`: the stack prints the question, waits, and the block gives the answer, a string or a number. The question and the answer are each cut to 200 letters, a console line. While it waits, the stack is `asking` to the debugger and is busy on that block, and live updates carry the oldest question still waiting as `inside.asking`: `{ "text": ..., "number": true }`. `POST /api/runs/{run}/answer` takes `{ "text": "..." }` for that question; questions are answered in the order they were asked, and an answer when nothing asks is left out. The answer goes into the console under the question. For a number, an answer that isn't one is followed by a line saying so, and the question stays. Only the stack that asked waits, so a run where nothing else is due is `Next::Asking`: its time goes on, and the answer wakes its thread. Stop, or the stack starting again, ends the wait. A project that starts with the Pi waits until someone opens it and answers. The page shows a line to type in under the console's lines while a question waits, unless it is only looking. A new question opens the console and flashes the line, and the line takes the typing if ZONK! was the last thing pressed. `zonk run` reads answers from the terminal, one a line, and doesn't print them again; if nothing is left to answer, it stops.

### The debugger

The editor's debugger pauses a running project, steps through it one block at a time and shows what it holds. Its panel opens on the right of the blocks, from the strip described under [Editor](#editor). Reaching a breakpoint opens it, in place of the lessons if they were open. A variable whose value changes during a run pops: its row flashes the variable blocks' color and the value grows for a moment, or only flashes with reduced motion. A pop that is still going isn't started again, so a value that changes all the time can't make the panel flash, and the first values of a run, or those shown when the panel opens, don't pop.

- **Where it can pause.** When a project is compiled, each step lists every block whose work begins with it, from the outside in: an event block at the top of its stack, the block in the stack, then the blocks that fill its spaces. A loop's decision lists the loop, so a loop pauses on every round. A breakpoint can be any of these blocks: an event block pauses its stack before the first block under it each time it starts, and a block that fills a space pauses before it is worked out. Step stops only at blocks in a stack. While a paused stack goes on, it passes only the block it was paused at, so a breakpoint further in on the same step still holds it. When a "wait until" looks again, nothing in its condition pauses it, or a breakpoint there would hold it at every tick.
- **Breakpoints** are block ids. The page sends them when it presses ZONK! or Step, and again whenever they change while the project runs. They live in the browser, not in the project, so a project that starts with the Pi never pauses.
- **Pausing.** Reaching a breakpoint, or Pause, puts the run in step mode: each stack stops before its next marked step. A stack in a wait or a note finishes that block first. Once every stack is paused, the run's clock stands still, so waits, notes and the timer carry on where they were.
- **Step over and Step out.** Step over is Step, except that a function the block uses runs whole: the stack doesn't pause again while it is deeper than where it started. Step out pauses after the block that used the function the stack is in. A breakpoint, or Pause, still stops either one.
- **Step** lets one paused stack do one block, taking turns between stacks. On a project that isn't running, Step starts it already paused. **Continue** leaves step mode and releases every paused stack; each pauses again at the next breakpoint.
- **Slow motion.** A run can wait before each step that Step would stop at, from 0.1 to 2 seconds, so a loop also waits before each round. The wait is a wait of its own, so the debugger shows the stack as running and the page marks the block it waits to do. A wait or a note after it counts from the end of the gap, and keeps its own length. Step mode skips the gap, and a "wait until" that looks again doesn't wait again. Turned off, a stack in a gap goes on at once. The page sends it only while the debugger is open, and grays every block a kid placed but those running or paused at and the blocks in their spaces; one that stops running fades back to gray over three times the wait before each block, so a trail is about three blocks long at any speed, or at once with reduced motion. At full speed nothing is gray: a block that stops running keeps its outline, fading over a second. In slow motion the outline fades with the color.
- **What pages see.** Live updates carry `inside` while a project runs: whether it is paused, the next block, whether Step out can be used, each variable's name, type and value, with a list sent whole as `list_of_numbers`, `list_of_strings` or `list_of_booleans` and `touched` giving the position of the item its stack's last block read or changed, what each stack is doing with any seconds left in its wait or note, each stack's call stack with each function's inputs and the block that used it, innermost first, the timer, and the seconds before each block in slow motion, or `null`. It is gone when the run ends.
- **Routes.** `POST /api/projects/{id}/run` takes `{ "step": true, "breakpoints": [ ... ], "slow": 0.5 }`, all optional. `POST /api/runs/{run}/pause`, `/step`, `/step-over`, `/step-out` and `/keep-going` act on a run, `/api/runs/{run}/breakpoints` takes `{ "blocks": [ ... ] }`, and `/api/runs/{run}/slow` takes `{ "seconds": 0.5 }`, or `null` for full speed. Each names the run, so an old page can't step a newer one.
- `zonk run` never pauses and never goes slowly: it sets no breakpoints and no slow motion.

## Modules

A module file describes one thing you can plug in. It names the module's parts, called signals, and its blocks. Rust supplies what each type of signal can do: one driver for each, in `crates/zonk-modules/src/drivers/`, listed once in `DRIVERS`. The plan to describe everything about a type in its driver is in [drivers.md](drivers.md).

```toml
schema = 1
id = "led_button"
name = "LED button"
sockets = "digital"
icon = "button"
tested = true

[signals]
light  = { type = "digital_out", pin = 1 }
button = { type = "digital_in", pin = 2, pull = "up", invert = true }

[[blocks]]
id = "set_light"
category = "lights"
text = "turn button light {socket} {on_off}"
use = "light.set"

[[blocks]]
id = "when_pressed"
category = "events"
text = "when button {socket} pressed"
use = "button.turned_on"
```

A new block starts on the board's first socket of the module's kind: `D5` for digital, `A0` for analog and `I2C` on the Base HAT. Every part of a kind starts on the same socket, so a module file doesn't choose one.

`use = "light.set"` means "this block sets the part called `light`". The action decides the block's shape and which slots its text must have, so a file can't describe a block that makes no sense. Text may put words or digits straight after a slot, as in `{socket}2`: the page shows the digits as words, not as part of the slot. A test checks that this table names every driver and every action it offers, and that a type without a driver says it is not built yet.

| Signal type | Actions | Good for |
|---|---|---|
| `digital_out` | `set`, `morse`, `is_on` | LED, relay |
| `digital_in` | `is_on`, `turned_on` | Button, touch, motion, tilt |
| `tone` | `play`, `start`, `stop`, `tune`, `morse` | Buzzer |
| `pulse_echo` | `distance`, `closer_than` | Ultrasonic ranger |
| `analog` | `level`, `passes` | Light, sound, knob, soil moisture |
| `i2c_value` | `value`, `passes` | Not built yet. I2C sensors with a simple reading |
| `dht` | `temperature`, `humidity` | DHT11. DHT22 later |
| `text_screen` | `show`, `clear`, and `color` with `backlight = true` | Grove 16 x 2 LCD, Grove LCD RGB Backlight |
| `servo` | `turn`, `angle` | Servo, in the PWM socket |
| `pwm_out` | `dim` | Anything to switch on and off many times a second, such as an LED to dim, in the PWM socket |
| `led_strip` | `set_led`, `set_all`, `off` | A ring, stick or strip of WS2813 LEDs, in the PWM socket. `leds` says how many it can number, up to 255. The built-in LED strip says 255, so one set of blocks works for any length |

- `is_on` on an output reads its pin back, so it says whether the pin is on. It can't tell whether a relay clicked or a light is plugged in.
- `passes` is one event block with a choice of `>` or `<`, saved as `above` or `below` in its `COMPARE` field.
- A strip's LEDs are numbered from 0 to one less than its `leds`, in the order the data wire reaches them, as the hardware and most code count; a ring is a strip with its ends joined. `set_led` sets one and leaves the rest as they are; the runner keeps every LED's color and sends the whole strip each time, and the HAT passes it on only as far as the last LED lit now or before, as the LEDs past that are dark already and a long strip takes a while to send. When a project starts, the HAT darkens the whole strip once. A number that isn't a whole number in that range is a `no_such_led` mistake for that stack. Colors are numbers from 0 to 255, as on the color screen. The strip goes dark when the project ends. The HAT's strip sends the colors to the strip helper, described under the drivers. If the helper can't light them, the HAT says `strip_unavailable` and the helper's log says why.
- `turn` takes an angle from 0 to 180 degrees. Angles past either end go to that end, as color numbers past 255 do, and each "turn servo" block that does this prints a line saying so in the console, once a run, so a loop doesn't fill it. The servo starts limp when a project takes it, even if a killed project left the PWM pulsing, and a dimmer starts dark. The servo holds its angle until the project ends, then goes limp. `angle` gives the angle the engine last sent it in this run, kept in the run's world, since a servo can't report its arm. Before the first turn it is a `not_sent_yet` error for that stack, with words from the servo's driver.

- `dim` takes how much of the time the pin is on, from 0 to 100 percent. The Pi's PWM switches the pin a thousand times a second, so an LED looks dimmer and doesn't flicker. A number past either end goes to that end, and each block that does this prints a line saying so in the console, once a run, as "turn servo" does. At 0 the pulses stop, and the pin goes off when the project ends.

- `works_at` lists the module's supply voltages, such as `["3.3V"]`. A module without `3.3V` is refused, because that is what the sockets supply. Left out, it is `["3.3V", "5V"]`, which fits Grove modules, so the built-in files leave it out.
- `standard` takes the standard blocks of the signals it names, instead of writing each block out. Only the `analog` driver offers them now: `standard = ["light"]` gives "when light level … > 50" and "light level", named after the signal and with the block IDs `when_level` and `level`. A block in `[[blocks]]` that uses the same action as a standard one takes its place, so a file can reword it or give it another ID; any other block is added after them. A module needs at least one block, its own or standard. Naming a signal that isn't there, or one whose type has no standard blocks, is refused.
- `icon` names the picture at the start of each of the module's blocks, so blocks of one color can be told apart and matched to the part in hand. It is one of Zonk's part icons in `brand/icons/parts/`: `button`, `led`, `buzzer`, `distance`, `knob`, `light`, `moisture`, `motion`, `sound`, `touch`, `temperature`, `relay`, `servo`, `strip`, `lcd`, `color_lcd`, `digital` or `analog`. A new part picks the one it is most like, so it needs no new program. Without `icon`, each block shows its drawer's icon. Any other name is refused.
- `pin = 1` is the socket's first signal wire and `pin = 2` its second. The board maps them to real pins. A servo, a dimmed output and an LED strip need the Pi's own timing, which only the PWM socket's first wire has, so a file that gives one of them `pin = 2` is refused when it is read, with "pin must be 1, because only pin 1 of the PWM socket can do this".
- IDs use small letters, digits and `_`. A saved block's type is `mod:led_button:set_light`. Wording can change freely; IDs can't change once released.
- A bad file is skipped. The status page shows the file, the line and what to fix.
- Built-in modules are embedded. Extra ones are read at startup from `zonk/modules` on the SD card's boot partition, which any computer can open.

### Adding a new kind of part

A new module of a kind Zonk already has, such as another analog sensor, needs only step 4. A new kind of part needs these, in order. Each step names what catches it if it is missed. `crates/zonk-web/tests/api/new_part.rs` is a worked example of steps 2 to 4: a dimmer that only that test knows.

1. **A board method, only if the hardware is new.** A part that no method of `Board` in `crates/zonk-board/src/lib.rs` can drive gets one, written for the real board in `zonk-hat` and for the in-memory board in `crates/zonk-board/src/memory.rs`, a `PartKind` in `crates/zonk-board/src/part.rs` that says which sockets and wires it may use, which both boards check, and a `zonk test` command to try it on the Pi. The compiler catches a board that lacks the method, and a `PartKind` without its rule or its rows in the table of placements. Only a person at the Pi catches a driver that is wrong on the pins, so the result goes under [Tried on a Pi](#tried-on-a-pi).
2. **The driver file,** in `crates/zonk-modules/src/drivers/`. It has a `Driver`, with the type's name, its kind of socket, its readings, its commands, the actions blocks may use, any standard blocks, and `read`, which reads a signal's settings into a `Signal` that connects the part. It also has a `Part` that does the commands, gives the readings and is made safe when a run ends. A part whose only setting is its pin uses `one_pin` as its `read`, or `one_timed_pin` if only the PWM socket's first wire can drive it, with the function that connects it, so it needs no `Signal` of its own. [drivers.md](drivers.md#a-driver) shows these types. `every_driver_has_its_own_type_and_offers_each_action_once` catches a driver that doesn't agree with itself, and `every_built_in_driver_does_each_command_it_declares` catches a command its part doesn't do.
3. **Its line in `DRIVERS`,** in `crates/zonk-modules/src/drivers.rs`. Without it the compiler warns that the driver is never used, and `the_built_in_modules_are_good` fails, because the module file in step 4 names a type nobody knows.
4. **The module file,** in `modules/`, with its signals, its blocks and an `icon`. `the_built_in_modules_are_good` catches a file that is refused, and `every_built_in_module_names_the_icon_of_its_part` one without its icon. The stored copies of what every block is and does, in `every_module_block_is_defined_as_the_stored_copy_says` and `every_module_block_does_what_the_stored_copy_says`, fail until `just store` adds the new blocks. Look at what it stored: nothing but the new blocks should change.
5. **Its row in the table of signal types,** above, and the block list in [blocks.md](blocks.md). `the_docs_name_every_driver_and_every_action_it_offers` catches a missing row or action.

### How universal is it?

**Analog: one driver fits all.** Every analog sensor gives a voltage, which the driver turns into a level from 0 to 100, so each needs only a short file. This is the built-in light sensor, without its event blocks:

```toml
schema = 1
id = "light_sensor"
name = "light sensor"
sockets = "analog"

[signals]
light = { type = "analog", pin = 1 }

[[blocks]]
id = "level"
category = "sensors"
text = "light level {socket}"
use = "light.level"
```

**I2C: partly.** Each chip has its own address and layout. If reading it means "ask for a register and scale the number", a file can describe it:

```toml
[signals]
temperature = { type = "i2c_value", address = 0x48, register = 0x00, format = "i16_be", scale = 0.0078125 }
```

Chips that need calculations, pictures or a setup sequence, such as many weather sensors, LCD screens and the thermal camera, each need a Rust driver. Blocks for them still come from a module file.

## Board and drivers

| Socket | Connects to |
|---|---|
| D5, D16, D18, D22, D24, D26 | BCM pins n and n+1 |
| PWM | BCM 12 and 13. The Pi's own PWM sends a servo its pulse on BCM 12, or switches a dimmed light, and the kernel then holds that pin, so the PWM socket takes only parts that use the PWM |
| A0, A2, A4, A6 | Channels n and n+1 of the HAT's analog chip, which is on the I2C bus |
| I2C (three) | The Pi's I2C bus. All three are the same bus, so blocks don't ask which one. Two modules with the same address can't be used together |

| Driver | How it works | Must prove on the Pi |
|---|---|---|
| Digital out | Sets a line. Safe state: off | |
| Digital in | Kernel edge events with a 20 ms debounce | Pull-up works through `gpiocdev` |
| Tone | One thread per buzzer in use, switching the pin at absolute deadlines. It alone owns the pin | Notes stay recognizable under load |
| Distance | One thread for all rangers, taking turns, at least 60 ms apart | Kernel timestamps catch the start of the echo after the pin switches from output to input |
| Servo | The Pi's PWM through `/sys/class/pwm`: a pulse every 20 ms, 0.6 ms at 0 degrees to 2.4 ms at 180. No thread, no timing work on the processor. Safe state: no pulses, so the arm goes limp | |
| Strip of LEDs | WS2813 LEDs, lit by a helper service of their own with the Pi's PWM fed by DMA, so the Zonk service never gets the Pi's memory. It shares the PWM socket with the servo, and the lease keeps them apart. See [LED strips](#led-strips). Safe state: every LED dark | The colors are right and steady on a busy Pi, at 3.3 V |
| Analog | One thread reads each analog sensor in use every 20 ms and keeps its newest level, so a block never waits for the bus. A chip that stops answering is an error for that sensor until it answers again | Levels follow the light, the knob and a clap |
| Temperature and humidity | One thread per DHT11 in use. It holds the wire low for 20 ms to ask, then the kernel times the edges of the answer, with room kept for all of them. The 40 high pulses before the sensor lets go of the wire are the bits: longer than 48 µs is a 1. A busy kernel can lose an edge that comes within about 25 µs of the one before, and then reports the next one going the wrong way. It still numbers every edge, so the bits are found by counting back from the last edge, and a bit missing its rise or its fall is read from the time between two falls or two rises instead: longer than 100 µs is a 1. The first bit is often lost while the wire is set to listen; it is the top bit of the humidity, which is never over 100, so it is 0. An answer whose check byte doesn't match, or whose numbers can't be real, is thrown away and asked again a second later; five in a row is an error. A good reading comes every two seconds | Kernel timestamps on a Pi 4 are close enough to tell 27 µs from 70 µs pulses |
| I2C | One thread owns the bus, with a time limit on every request. Reads the analog chip and I2C sensors in turn. Each address that answers is opened once and kept open; one where nobody answers, or the bus fails, is opened again next time | **The bus works at all.** It once appeared stuck low. Checked first, with nothing plugged in |
| LCD screen | Two chips on the I2C bus: one for text, one for the backlight color. Finds the version by which backlight address answers | Text and color on the version in hand |

Distance rules:

- cm = echo time in microseconds ÷ 58, capped at 350. An echo of 30 ms or more means nothing is in range: 350.
- **No echo at all:** three in a row is an error. So is three seconds of pings that were all too late to time.
- Blocks see distances to a tenth of a centimeter or inch.
- **The end of an echo without its start:** that reading is thrown away and isn't counted as a miss, because it means the Pi was late, not that the sensor failed. The next 50 pings are then timed by watching the pin instead of by the kernel, which uses more processor time. On a Pi 4 with all four cores busy, that only helps if Zonk has a higher priority than the other programs: 19 of 100 pings were then too late, compared with more than 90 without the priority or without the watching. So the service file sets `Nice=-10`. With three cores busy or fewer, at most 1 of 100 was late.
- Blocks see the median of the last three readings. The first single reading is enough to begin, and the limit for it grows with the number of rangers.

### Voltage

Every socket on the Base HAT supplies 3.3 V, and Seeed says 5 V modules don't work in it. Higher voltage on a signal wire can damage the Pi. So each built-in module file records which voltages it accepts, and the teacher guide lists modules that don't fit.

### The LCD screen

The Grove 16 x 2 LCD (white on blue) and the Grove LCD RGB Backlight both have 2 lines of 16 characters and the same text chip. Only the RGB one has a backlight chip. From Seeed's documentation and library:

| Version on the board | Power | Text address | Backlight address | On the Base HAT |
|---|---|---|---|---|
| V5.0 | 3.3 V or 5 V | `0x3E` | `0x30` | Supported |
| V4.0 and earlier | 5 V only | `0x3E` | `0x62` | Not directly. The driver knows it, but it needs its own 5 V supply and a level converter on the signal wires |

- One thread owns the screen. Blocks only change what it should show, so they never wait for the bus.
- Text is sent only when it changes, and at most 5 times a second, so a tight loop can't flood the bus.
- A line longer than 16 characters is cut off. Characters the screen can't show become "?". "°" becomes the screen's own degree sign.
- Stop clears the text and turns the backlight off. Showing text after a clear turns the backlight back on, in its last color.
- With the RGB screen's blocks and a plain screen, text still works. Only a color block says the screen has no color light.
- Both screens answer at `0x3E`, so one is plugged in at a time, and the screen is leased like a socket.
- A screen that is unplugged and plugged back in has lost its settings and text. When a write to it fails, the thread forgets the setup and does it again, with every line and the light, once the screen answers. Once a second it also sends the screen a command that changes nothing, so a screen pulled out while its text stayed the same is found too. A screen answers on the bus as soon as it has power but ignores commands for a while, so the setup asks first and then waits 50 ms, as Seeed's library does; without the wait, a screen found the moment it was plugged back in stayed blank. This was seen on the Pi.
- The setup steps, the waits and the backlight registers come from Seeed's library. They haven't been tried on a screen yet. `zonk test screen` and `zonk test color screen` check them on the Pi.

### LED strips

A strip, stick or ring of WS2813 LEDs goes in the PWM socket. Its colors cross a line that nothing else in Zonk crosses: the LEDs need the Pi's memory directly, which is close to root, so the Zonk service hands them to a helper service that has that access and nothing else.

```text
 Zonk service (user zonk)                        zonk-strip service (root, CAP_SYS_RAWIO only)
 ┌──────────────────────────────┐                ┌──────────────────────────────────────────┐
 │ engine: "set LED strip LED"  │                │ Helper (strip/helper.rs)                 │
 │   │                          │                │   one project at a time                  │
 │   ▼                          │  Unix socket   │   │                                      │
 │ driver (led_strip.rs):       │  /run/zonk-    │   ▼                                      │
 │   keeps every LED's color,   │  strip/socket  │ PwmDma (strip/pwm_dma.rs)                │
 │   sends the whole list       │  (zonk group)  │   colors ─▶ PWM bits (strip/signal.rs)   │
 │   │                          │                │   DMA keeps the PWM's queue full         │
 │   ▼                          │ colors ──────▶ │   │                                      │
 │ HelperStrip (strip/client.rs)│ ◀── done, or   │   ▼                                      │
 │   one connection per run     │   a sentence   │ ThisPi (strip/pi.rs): registers through  │
 └──────────────────────────────┘                │   /dev/mem, memory through /dev/vcio     │
                                                 └──────────────────┬───────────────────────┘
                                                                    ▼
                                                    pin 12 (PWM socket) ─▶ LED 0, 1, 2 …
```

**What each part does.**

| Part | File | Job | Tested with |
|---|---|---|---|
| Module | `modules/led_strip.toml` | Three blocks: set one LED, set all, off. `leds = 255`, so one module works for any length; an LED past the end of a shorter strip lights nothing, as on the hardware | Module tests |
| Driver | `zonk-modules/src/drivers/led_strip.rs` | Keeps the color of every LED for the run, changes the ones a block sets, and sends the whole list each time. An LED number that isn't a whole number from 0 to `leds` − 1 is an error a kid can read. Stop, an error or the end of a run sends all dark | The in-memory board |
| Board trait | `zonk-board`: `Strip::show` | Shows a list of colors in place of what was there, and returns once they are lit | The in-memory board |
| Client | `zonk-hat/src/strip/client.rs` | Connects to the helper when a project starts using the strip, sends colors, waits up to 3 seconds for the answer, and hangs up when the run ends. If the connection is lost, as when the helper restarts, the next colors connect again and send the whole strip, every LED past them dark; if that fails too, the block says `strip_unavailable` and the next one tries again. A sentence from the helper is passed on without connecting again | A helper on a test socket, and one that stops and starts again |
| Messages | `zonk-hat/src/strip/message.rs` | Colors out: the number of LEDs, then red, green and blue bytes. Answer back: one byte for shown, or failed with a sentence for the log | Round trips, and damaged or cut-off messages |
| Helper | `zonk-hat/src/strip/helper.rs` and `zonk/src/strip_helper.rs` | Listens on the socket, serves one project at a time, and makes another wait a second before it is told the strip is busy. Takes the PWM with the first colors and gives it back, dark, when the project hangs up | A fake `Lights` |
| Signal | `zonk-hat/src/strip/signal.rs` | Turns colors into the PWM's words: 3 PWM bits for each LED bit (100 for 0, 110 for 1), green, red, blue, highest bit first, then 320 µs low so they show | Exact bit patterns |
| Driver | `zonk-hat/src/strip/pwm_dma.rs` | What `rpi_ws281x` does: sets the PWM's clock from the crystal to about 2.4 MHz, points DMA channel 10 at the words, and waits for it to finish. Saves what Linux had set for the PWM, its clock and pin 12 first, and puts it back after. While a strip has them, that is also kept in `/run/zonk-strip/linux-pwm` (`strip/saved.rs`), so a helper that ends badly is followed by one that puts it back | A fake `Hardware` that records every register write, and damaged or cut-off files |
| Registers | `zonk-hat/src/strip/pi.rs` | The only file that touches the Pi: maps the registers through `/dev/mem` and asks the firmware for memory the DMA can reach through `/dev/vcio`. Refuses a Pi 5, whose pins are on another chip | Only on a Pi: `zonk test strip PWM 20`. Left out of `just coverage` |

**Why a helper, and why it is safe.** Linux's PWM driver can't time pulses this short or keep them going without a gap, and the SPI data pin isn't on any socket's first wire, so only the PWM fed by DMA works. That needs `/dev/mem`. Giving it to the Zonk service would put the whole Pi in reach of anything that broke the web server, so the service that faces the network never has it. The helper has no network, a read-only system, only `CAP_SYS_RAWIO`, `/dev/mem` and `/dev/vcio`, and a socket only the `zonk` group can open. All it can be asked to do is show a list of colors.

**Sharing the PWM socket with the servo.** The servo uses Linux's PWM driver on the same pin. The two never run at once, because both lease the PWM socket, so one project can't have both. The helper only takes the PWM while a strip is in use: it saves Linux's settings when a project sends its first colors and puts them back when the project lets go, so a servo works as before afterwards. Before it changes a register, it also writes them, with the firmware's handle for the DMA's memory, to a small file beside its socket, and removes the file once everything is given back. If the helper is killed or crashes while a project has a strip, the service starts it again and keeps the folder (`RuntimeDirectoryPreserve=restart`); the new helper finds the file, stops the DMA, puts Linux's settings back and gives the firmware its memory back. A file that is damaged, cut off or from another version is removed, and nothing is written from it. The folder is in memory, so a restart of the Pi clears it, as it does the registers. It leaves DMA channel 10 alone if something else is using it. Linux can hand that channel to its own drivers too, but it is the last of the eight it gives out, lowest first, and only one of them was in use when this was checked on a Pi 4; the two channels Linux doesn't have belong to the GPU's firmware.

**Power.** The LEDs are made for 5 V and run dimmer at the socket's 3.3 V. A long strip at full white needs more current than a socket gives, so the module file says to keep the colors low or give the strip its own supply.

### When the bus doesn't answer

If the bus is stuck, digital sockets keep working and the message says "I can't reach the analog and I2C sockets."

### Making outputs safe

| What happens | What turns things off |
|---|---|
| Stop, or a project ends | The board, for that project's outputs. Each output's thread confirms |
| An output doesn't confirm | The process exits, so systemd runs `zonk all-off`. The run tells the program straight away, not through the log, and the log gets 2 seconds at most to save the line that says so. A log that is behind or a slow card can't keep the output on for longer |
| A project's thread fails | The supervisor makes that project's outputs safe and reports it. Others continue |
| A board thread fails | The process exits, so `zonk all-off` runs |
| The service stops, crashes or is killed | systemd runs `zonk all-off` after every stop. It turns off every pin left as an output and stops the PWM socket's pulses |
| The program hangs | systemd's watchdog. Zonk answers it only if every running project and the log writer have checked in. After 20 seconds without an answer it is ended and started again |

On Raspberry Pi's kernel a pin keeps its level after a program exits, so a killed process leaves lights on until `all-off` has run. This was seen on the Pi. The Pi's PWM keeps pulsing too, so a servo keeps pushing and a dimmed light stays on. `all-off` takes the PWM socket's channel, stops it and gives it back; a Pi whose PWM isn't turned on yet has nothing to stop. It tries the pins and the PWM, then reports the first that failed.

### Staying reachable

A bad project or setting must never need a terminal to fix.

- systemd restarts Zonk whenever it ends: after 1 second at first, and when it keeps ending, as when another program has the port, after longer each time, up to 30 seconds. The wait goes back to 1 second only when the Pi starts or someone starts Zonk by hand, because systemd counts restarts since then.
- The one exception is a `/etc/zonk/zonk.toml`, or options after `zonk serve`, that can't be used. Zonk exits with code 78, and the service ends as failed with the message last in its log, because starting again would only end the same way. That file is changed in a terminal anyway, and `sudo systemctl restart zonk` starts Zonk again. Every other failure exits with code 1.
- After two failures within a minute, or three within half an hour, Zonk starts without any startup projects. They start again once half an hour has gone by with no failure. The status page says so and names them.
- A failure is an end without everything being turned off first. Zonk notes each start and each good end in its data folder, and a failure when it starts again, so systemd's wait counts towards the time between failures. With waits of up to 30 seconds, a project that keeps ending Zonk is held back at the same start as with waits of 1 second, or at most one start later once the waits are at their longest. Tests in `starts.rs` work this out from the waits in `zonk.service`. Times count from when the Pi turned on, because its date can jump. Pulling the plug doesn't count as a failure, because kids do that all the time.
- With a missing or broken `settings.toml`, Zonk uses the last good settings and shows what is wrong.

## Web

| Request | Purpose |
|---|---|
| `GET /`, `GET /status` and `GET /lessons` | Editor, status page and lessons page |
| `GET /api/hello`, `POST /api/login` | The Pi's name; class code in, cookie out |
| `GET /api/blocks` | Block definitions and toolbox, built from Rust and the module files |
| `/api/projects`, `/api/projects/{id}` | List, create, open, close, rename, duplicate, autosave, delete |
| `/api/trash`, `/api/trash/{id}` | List deleted projects, bring one back, and remove one or all of them for good with `DELETE` |
| `/api/projects/{id}/checkpoints` | List, make, go back |
| `GET /api/projects/{id}/log` | Read or download the log |
| `GET /api/projects/{id}/file` | The project's name and blocks as a file to keep, which a pathway reads as a starter project |
| `POST /api/projects/{id}/run`, `POST /api/runs/{run}/stop`, `POST /api/stop-everything` | Run and stop |
| `POST /api/tune/play`, `POST /api/tune/stop` | Try a tune while drawing it |
| `GET /api/status` | What a teacher should fix, the version and the source address |
| `GET /api/lessons` | The user guide as lessons: its first words, each `##` section as HTML, and its last words. Block samples carry their blocks |
| `GET /api/pathways`, `GET /api/pathways/{id}` | The Zonk guide, then each teacher's pathway that could be read, with its tabs' names and the modules it needs that this Pi hasn't got; one pathway's tabs, each with its lessons as `/api/lessons` gives them. A pathway that can't be read is left out, and the status page says why. See [pathways.md](pathways.md) |
| `GET /api/pathways/{id}/pictures/{path}` | A pathway's PNG, JPEG or SVG picture. Each is sent with a policy that sandboxes it and lets it load nothing, so an SVG can't run anything even when opened on its own |
| `GET /api/live` (WebSocket) | Live readings, running blocks, errors, run state, pings |

Live updates are combined and sent at most 10 times a second. The runner, the store and the server each count changes to what every page sees, over a `tokio::sync::watch` channel, and the runner also counts for each project what only that project's pages see of its run: the lines it prints, its busy blocks and its readings. The store does the same for the lines of each project's log. A page's connection waits on the counts for every page and on the ones for the project it has open, so it looks again only after a change it would show, and a project that prints doesn't wake another project's pages. While nothing changes, it only says every 3 seconds that the Pi is still there.

Every live message says what it is in `kind`. The Pi sends `seen`, what the page should show now, and a page sends `watching`, the project it has open. The types are in `zonk-wire`. Whoever gets a kind it doesn't know leaves it alone, so a new kind can be added later. The first message of a connection also carries `version`. A page that doesn't know that version stops showing what the Pi sends and asks to be refreshed.

### Editor

- Plain HTML, CSS and JavaScript modules. No build step.
- An import map points `blockly/core` at a small file that re-exports `Theme` and `Themes` from the prebuilt Blockly, so `brand/blockly-theme.js` is used as it is.
- Blockly starts only after Rubik has loaded, because it measures words once.
- Blockly's `media` option points at our copy. Its default is a Google address.
- Block definitions come from `/api/blocks`, each with the type it gives and the types its inputs take, as Blockly connection checks. JavaScript adds only what Blockly can't take as data: "New message", "New variable" with its type, placeholder blocks, the tune grid and the Morse buttons.
- **One list of built-in blocks.** `BuiltIn` in `zonk-engine` lists every built-in block once: its type, its shape, its slots with their types, and the choices of its lists. It holds one of three enums, by shape: `StartBlock` for blocks that start a stack, `StepBlock` for blocks that go in a stack, and `ValueBlock` for blocks that give a value. The compiler reads a stack through `StepBlock` and a slot through `ValueBlock`, so it has no cases for a block of the wrong shape. Each list to pick from on a block is a type too, such as `MathChoice`, whose choices give the names a saved project keeps; the compiler reads a choice back into its type, and the editor gives each choice its words in a match that doesn't build if one is missing. The compiler fills slots and checks choices from the list, and `/api/blocks` draws each block from it, adding only the words, tips and starting values. The blocks that use functions are listed too, marked as drawn by `functions.js`, because their slots follow the function, and so are the blocks that grow. The switch and the "if" grow by parts, and `GROWS` in `zonk-engine` describes each once, row by row: the rows it always has, what one more part adds and what its end adds. The compiler reads a saved block by those names, `/api/blocks` sends the description under `grows`, and `grow.js` builds the block from it, so the page's scripts name none of its slots. `switch.js` adds only that the cases' boxes follow the type of the value. Tests check the list against the compiler and against both kinds of drawing, both ways.
- **Functions.** `functions.js` keeps the project's functions beside its variables, saved as `zonk_functions`. A change to one is an undoable event, and every block that makes, uses or reads it is rebuilt from that list, so a renamed input or a new one shows up everywhere at once. The Functions drawer is drawn each time it opens. A function's block can't be deleted while something uses it, and copying a block that uses a function takes the function along.
- **Types.** A small renderer based on zelos gives strings square ends; zelos already makes numbers round and booleans six-sided. A connection checker remembers why a block was refused, so dropping it near a space it doesn't fit says why. A variable's get and set blocks take the shape of the variable's type, and a compare block's other side follows the first.
- **Kept in the browser.** Panel sizes and choices, breakpoints, the copied blocks and changes not sent yet go through `web/editor/kept.js`, under names that start with `zonk:`. Names that started with `zonk-` before are moved the first time they are read. The console and each side panel share one resizer, `web/editor/resize.js`, which fits them to the room again when the window changes size.
- **The strip.** A strip of sideways buttons at the right edge opens one panel beside the blocks: the debugger or the lessons, never both, and more later. A button's arrow points the way its panel goes. Each panel's title is a grip, as the console's top edge is: dragged, or moved with the arrow keys, Home and End, the panel is from 260 pixels to 70% of the room wide. Below the title it scrolls. The page keeps which panel is open and each one's width in the browser. With no project open, the welcome takes the blocks' place and the strip stays beside it, so the lessons can open first; the debugger needs a project.
- **Lessons.** `docs/user-guide.md` is built into the program. When Zonk starts, `pulldown-cmark` turns each `##` section into a lesson of HTML, with the guide's first and last words apart. Each ```` ```zonk ```` sample in the guide is read with the words of this Pi's blocks into a project, which the page draws as blocks that can't be moved or reached, at three quarters of the editor's size. The sample's text stays in the page for screen readers. A sample that the Pi's blocks can't read, such as one for a module it doesn't have, stays text, and the log says why. A test reads every sample with every module and runs it in the engine, so a block whose words change can't leave the guide behind. The way samples are written is in `CONTRIBUTING.md`. Teachers' own lessons, in pathways of tabs, are described in [pathways.md](pathways.md). With pathways on the Pi, a picker at the top of the panel chooses the Zonk guide or a pathway, and the chosen pathway's tabs choose which lessons are listed. The panel keeps its place as one string, such as `club-week/day-one/lights`, written the same way as links between a pathway's lessons, so a link, the kept place and the pop-out page's address all name a lesson alike. A pathway or tab that has gone falls back to the Zonk guide.
- **Pointing at parts.** A lesson's bold words that name a part of the editor, such as **ZONK!** or **Keep open**, become buttons that put a ring around that part. `web/editor/pointer.js` lists the parts by their words. Each has places to try in turn: the part itself, then the place that leads to it, so **Make a function** rings the Functions drawer until the drawer opens, then moves to its button. The ring is an `ink` outline with a gap, follows its part as the page moves, stays inside the window, and goes away when the part itself is pressed, another lesson opens or the lessons close. A part that isn't on the page says so under the words that named it. A numbered list can be gone through one step at a time, with Back and Next or by pressing a step, and each step rings the last part it names. The lessons page, in its own tab, sends the words to the editor's tab with a `BroadcastChannel`, so the ring shows there. A test checks that every part in the list is named in the guide and can be found on the page. HTML written in the guide becomes text. A lesson's name is made from its title as GitHub makes heading links, so `[the debugger](#find-bugs-with-the-debugger)` works on GitHub and in Zonk, and links to other files in `docs/` go to GitHub, marked as needing the internet. A test checks that every link goes to a lesson or the web. The panel keeps the open lesson in the browser, and its pop-out button opens the same lesson at `/lessons#name`, a page of its own that the browser's Back and Forward move through.
- **Old projects.** Before an older project opens, `upgrade.js` gives untyped variables the number type and takes out each block that no longer fits. The block goes beside its old place with a note, and its space is left empty. Blocks that were renamed or merged since, such as "repeat until", "if else" and "goes above", are not turned into the newer ones: a project that still has one shows it as a block this Zonk doesn't have. The damage check compares against the upgraded project. Variable blocks keep the names Blockly looks for: `variables_get`, `variables_set` and `math_change`. Other built-in blocks start with `zonk_`.

**ZONK! and Stop.** One button does both. ZONK! stays pressed until the Pi answers and the page hears about the new run, and a press meanwhile does nothing. Only then, while the Pi says the project runs, is paused or keeps things on, it is Stop, with Stop's square, word and look, so it never stops the run before. When the same project opens again, after going back to a checkpoint or because another page changed it, Stop stays and still knows the run it stops; another project opened is ZONK! until the Pi says it runs. When the run ends it is ZONK! again. To run changed blocks a kid doesn't need to press it twice: changing what the blocks do already stops the run. A tag beside ZONK! says Starting, Running, Paused or Still on, only as the Pi says. All four words sit in one place and only one shows, so the tag is as wide as the longest even when empty and never moves what is beside it. Rev, the brand's runner, stands to the right of ZONK! while a project is open. The tag, the button and the runner wrap together, to the right, when the top bar is full, so he never ends up alone. At 1280 pixels wide the whole bar fits on one row, even with the longest project name: the name is cut short at 10 em on its button and is whole in the button's tip. A long saving problem or "Only looking" can still push them onto a second row. The welcome page has its own runner, so he steps aside there, but his place is kept, and the button keeps one width in every state, ZONK! or Stop, so it never moves. He runs on the spot in two frames of legs and arms while blocks run, a stride every 0.36 s; in slow motion a stride takes as long as the wait before each block, when that is longer, and follows the slider as it moves. He stands still when they're paused, when things are only kept on, and with reduced motion. The status line at the bottom says the same to screen readers. When the Pi can't be reached, nothing says running. These rules are in `web/editor/state.js`, which keeps the open project, whether ZONK! is pressed and what the Pi last said, and gives what to show after each event without touching the page, so they are tested on their own; `main.js` writes what it gives.

**Undo, copy and paste.** Tested in the pinned Blockly: undo, redo, copy, cut, paste, duplicate and delete all work from the keyboard, and undo goes back up to 1,024 steps. The editor adds:

- Undo and Redo buttons with words, because many kids don't know the shortcuts and tablets have no Ctrl key.
- Copying a block takes everything below it, as Duplicate does in Scratch. Blockly copies only the one block.
- Copying between projects. Pasting into a newly opened project did nothing in the test, so the editor keeps its own copy in the browser.
- Undo history ends when a page is refreshed or a project is opened. Checkpoints cover going back further than that.

Stock Blockly doesn't meet the brand book in these places, so the editor overrides them:

| Stock behavior | Change |
|---|---|
| Dropdown words are white on bright blocks | Dark words, and sockets get a white badge |
| Menus are small, in the block's color with white words | Our own colors, with each choice at least 44 px high |
| Menus In Title Case | Sentence case |
| Running blocks are embossed and selected blocks glow | A flat outline |
| Fields are 36 px high | On a touchscreen, start at a zoom where they are at least 44 px. With a mouse, blocks open at their normal size |
| Every page opens at the same zoom | The browser remembers the last size used |
| Zooming changes the size of the blocks in the drawer too | The drawer keeps one size |
| Ctrl and the wheel scroll the blocks, and the browser zooms the whole page | They zoom the blocks around the pointer, one button step for each turn of a mouse wheel, and a pinch on a trackpad does too. The page keeps its size, and the browser's own zoom still works from its menu or Ctrl and + or − |
| The drawer closes after each block, and covers the blocks behind it | A "Keep open" switch. The block area then moves over to make room |
| The toolbox uses a system font | Rubik |
| A part's block looks like any other in its drawer | Its part's icon comes first, in the color of its words, with a thin line before them. Zonk's own field draws it from the icon file as a mask, and it starts at the block's edge as words do |
| Each drawer has a colored stripe beside its name | A rounded tile in the drawer's color with the drawer's icon on it, from `brand/icons/drawers/`. The picked drawer's tile has a ring, so colors aren't the only way to tell drawers apart |

**Long stacks.** Left alone, Blockly takes 6.8 seconds to open a stack of 200 blocks. Each time it measures a field's words it asks the browser for their font, which makes the browser rework the styles of the whole half-built stack. The editor avoids this without changing Blockly's files:

1. Hide the block area while a project loads, and show it when drawing is done. Blockly measures words on a separate canvas, so hidden blocks still get the right size.
2. While loading, remember each kind of text's font instead of asking again.

Time to open and show one stack, in Firefox on a desktop, with two dropdowns in each block:

| Blocks in one stack | Before | After | Adding a block at the end, after |
|---|---|---|---|
| 100 | 0.6 s | 0.05 s | 0.04 s |
| 200 | 6.8 s | 0.2 s | 0.1 s |
| 400 | not measured | 0.9 s | 0.7 s |
| 1,000 | not measured | 11 s | 11 s |

Block positions, sizes and outlines were identical with and without the fix at 100 and 200 blocks. Beyond about 400 the remaining time is the browser drawing blocks nested hundreds deep, which this doesn't fix. So the editor suggests splitting a stack at 200 blocks, and the limit is 500. Comments on every tenth block made no difference. **[test: before the first release, in Chrome on a school laptop]**

### Safety

The threat is a curious student on the classroom network, not a determined attacker.

Who can open the editor is two separate choices:

| `address` in `zonk.toml` | `class_code` in `settings.toml` | Who gets in |
|---|---|---|
| Left out | Left out | Only someone at the Pi. This is the default |
| `"0.0.0.0"` | Left out | Anyone on the network |
| `"0.0.0.0"` | Set | Anyone on the network who knows the code |

- Opening a Pi to the network is always a choice someone made. The status page and Zonk's first lines say who can reach it.
- Wrong guesses at the class code are slowed down.
- If the teacher's settings can't be read, the last good ones are used. If there never were good ones, the Pi is locked and the page says what to fix, because the unreadable file may ask for a class code. A settings file with nothing in it counts as one that can't be read: a save that was cut short leaves one, and it may have lost a class code.
- `Host` and `Origin` are checked with or without a class code, so another website open in the same browser can't reach Zonk.
- The cookie is `HttpOnly` and `SameSite=Strict`.
- `Host` must be an IP address, the Pi's name, that name with a number the network added, or one of the other names in `names` in `/etc/zonk/zonk.toml`, exactly as written there. An ending that isn't in the list is never let in, because a website controls every name under its own: `zonk-07.lan.evil.example` stays refused. `Origin` must match `Host`, for WebSockets too. The referrer policy is `same-origin`: `no-referrer` would also hide the origin of a closing page's goodbye, which would then be refused.
- Content security policy: everything from this Pi only; scripts limited to our files plus a hash for the import map; inline styles allowed, because Blockly needs them.
- Names, messages and log text are always inserted as text, never as HTML.
- The service runs as its own user with access to GPIO, I2C and its data folder only.
- **Accepted risk:** traffic isn't encrypted, so someone capturing it could read the class code.
- **Accepted risk:** on the network without a class code, anyone there can change, run and delete projects.

| Limit | Value |
|---|---|
| Project size | 1 MB |
| Blocks in one project | 1,000 |
| Blocks in one stack | 500. The editor suggests splitting at 200 |
| JSON nesting | 2,000 levels |
| Scripts running in one project | 200, then a clear error |
| Text value length | 200 characters. More is a mistake shown on the text block |
| Saved projects | 200 |

## Setup and settings

- Each Pi needs its own name, such as `zonk-07`, so students don't open each other's. Kids then visit `http://zonk-07.local`. If the school blocks such names, they visit a name the school's network gives the Pi, such as `http://zonk-07.lan`, listed in `names` in `/etc/zonk/zonk.toml`, or else the Pi's IP address.
- `zonk/settings.toml` on the boot partition holds the Pi's name and, if wanted, a class code, so a teacher can set or recover them by putting the SD card in any computer.
- `/etc/zonk/zonk.toml` holds everything else: port, network address, other names the network gives the Pi, data folder, log size and limits. It's for whoever looks after the Pi. No setting is in both files.
- Only the Pi itself can open the editor until `address` is changed. Students on other computers need `address = "0.0.0.0"`.
- The editor is on port 80, so the address needs no number. The service gets only the permission to use low ports, not root. The port can be changed in `/etc/zonk/zonk.toml`.
- `zonk serve` takes `--config` (`-c`) with another file to use in place of `/etc/zonk/zonk.toml`, `--listen` (`-l`) with an address, a port or both, and `--password` (`-p`), which asks for a password twice without showing it. They count for that run only, and the last two come before both files. The service uses none of them. A password typed as part of the command is refused, because it would stay in the terminal's history and show in the list of running programs.
- Without `/etc/zonk/zonk.toml`, built-in defaults apply. Updating Zonk never overwrites changes made to it.
- A small setup step with root access, `zonk set-name`, applies the name before the network starts. The main service has no root access.
- A second service, `zonk-strip`, runs `zonk strip-helper`, which lights strips of LEDs. It runs as root, because the LEDs need the Pi's memory, but with nothing else: only that capability (`CAP_SYS_RAWIO`), `/dev/mem` and the firmware's `/dev/vcio`, no network, and the rest of the system read-only. It always runs and restarts if it stops. The Zonk service starts after it.
- A name that a network can't use is left out, and the status page says so.
- The package is built by `just package` from `packaging/`. It adds the program, its three services (`zonk`, `zonk-name` and `zonk-strip`), the `zonk` user and the two settings files, and turns on I2C the first time. It also adds `gpio=5,6=pd` to the Pi's `config.txt`, once: the Pi pulls pins 0 to 8 up as it turns on, so a buzzer on D5 would sound until Zonk takes the pin. It's a pull and not a low output, because a button pressed on D5 would short a pin that's driven low. It also adds `dtoverlay=pwm,pin=12,func=4` for servos, which works from the next start; until then a servo block says to restart the Pi. The Pi's headphone jack uses the same PWM, so its sound may stop working; Zonk's sound comes from the buzzer. Each line is added once, under a line saying what it is for, so one a teacher turns off with `#` stays off. Removing the package takes both lines out again. Updating or removing it never touches projects or the teacher's settings.
- On Raspberry Pi OS set up with cloud-init, `/etc/hosts` gets the old name back at each start. Only the Pi itself looks there, and all it does is make `sudo` print a warning.

## Testing

| Layer | How |
|---|---|
| Engine | Fake clock and recorded device actions. No threads or sleeping |
| Modules | Good and bad files, with the error text checked |
| Project store | Interrupted saves, full disk, two pages, going back |
| Supervisor and web | Real server with the in-memory board: lease clashes, leases released after a failure, closing and reopening a page |
| Editor | `just test-editor` drives a real Firefox against a real server with the in-memory board. It covers building, saving, losing the connection, missing modules, long stacks, two pages, running, tunes, and whether words can be read and buttons can be tapped in both themes |
| Package and services | `just test-package` looks inside the package and has systemd check every service, and that installing turns each on and removing turns each off. Installing, updating, crashing, hanging and removing were tried by hand in a Debian 13 container |
| Drivers | On the Pi, with `zonk test` and a person pressing, looking and listening |
| A build on a Pi | `zonk-pi-test` on another computer runs each check in `checks/` on the Pi and asks a person what the part did. Its own tests run it against a real server with the in-memory board |

Only two files can't be tested without a Pi: `hardware.rs`, which makes the pin and I2C calls and decides nothing, and the `zonk test` commands. Coverage leaves them out.

The in-memory board only records actions and replays readings. It takes each kind of part only where the Base HAT does, with the same errors, because both boards check `PartKind` in `crates/zonk-board/src/part.rs`, and one table of placements is run against both so they can't drift apart. Beyond that it doesn't imitate hardware, and passing against it says nothing about the drivers.

### Tried on a Pi

On a Pi 4 with the Base HAT, Debian 13 and no other work, in December 2026:

| What | Result |
|---|---|
| Distance sensor on D22 | 100 pings, all answered, steady to 0.1 cm |
| Distance sensor with three cores busy | At most 1 of 100 pings lost |
| 100 waits of 0.05 seconds | 5.0001 seconds in all, so songs stay in time |
| Ten tight `forever` loops in one project | About 3% of one core |
| Waiting for a button and a distance | About 1% of one core |
| 20 minutes of lights, distance and messages | 12,000 loops in exactly 1,200 seconds. Memory didn't grow |
| `forever` with a wait of 0 | About 3% of one core |
| Stop while a loop sets the light as fast as it can | Off, and the program ended, after 4 ms |
| Ctrl+C or a request to end, with the light on | The pin went low |
| The editor, from a browser on another computer | Opens in about 0.3 seconds. ZONK! to "Running" takes about 0.1 seconds. Zonk uses about 7 MB of memory |
| Opening a stack of 400 blocks from the Pi | 0.9 seconds |
| Killed with `kill -9` 0.3 seconds after a change, then started again | The change was kept. The open page came back by itself after 2 seconds |
| Killed with `kill -9` while a tone plays | The pin can stay high. `zonk all-off` then turns it off |
| LED button on D16, with `zonk test` and a person | Each press was seen, and the light went on and off |
| Buzzer on D5, with `zonk test` and a person | A 440 Hz tone and a song played, and stopped |
| Projects from the editor: a doorbell, and a tone that rises and falls on a press | They worked as built |
| The package, installed and installed again | The service started at boot with `Nice=-10` and served the editor |
| The service crashing while a project kept a light on | The light went off and the project started again. After a second crash within a minute, the projects were left off and the status page said why |
| The I2C bus, with nothing plugged in | The analog chip at 0x04 answered |
| Light sensor, with a person | It worked, read through the analog chip |
| Moisture sensor, with a person | It worked |
| Relay, with a person: "turn relay" and "relay on?" | It clicked on and off, and "on?" gave the right answer |
| Grove temperature and humidity sensor v1.2 (a DHT11) on D24, with `zonk test air` | The kernel lost edges of the short pulses and reported the next edge the wrong way, so none of 15 tries read. Read from the kernel's edge numbers, 27 of 30 did |
| The same sensor from its blocks, with a person | They gave the temperature and humidity |
| Grove servo in the PWM socket, at the sockets' 3.3 V, with pulses of 0.6 to 2.4 ms written to the PWM files by hand, and a person | It turned to the middle, each end and back |
| `zonk test servo PWM` on the same servo | It ran without errors and gave the PWM back. Nobody watched the arm yet |
| The same servo from its blocks, with a person | It turned |
| Grove LED, with a person | It worked |
| Knob (Grove rotary angle sensor), with a person | It worked, read through the analog chip |
| An LCD screen, with a person | It worked |
| Morse on the buzzer, with a person | It played |
| Turning the Pi off and on, twice, with a project set to start with it | It started by itself each time, about 11 seconds after power came on |
| Two projects set to start with the Pi, both using the buzzer on D5 | The first one switched on started. The second didn't, and its log named the first |
| A buzzer on D5 while the Pi starts | It sounded until Zonk took the pin, because the Pi pulls pins 0 to 8 up as it turns on |

Not tried yet: setting the Pi's name, the class code prompt of `zonk serve --password`, unplugging the distance sensor while a project runs, the two screens, and the LED, touch sensor, motion sensor, sound sensor and knob. `zonk test analog A0` reads an analog socket the way a project does, and `zonk test air D5` asks a temperature sensor 15 times and says why any answer was thrown away. A test in `zonk-modules` names each built-in module that is still to try.

## Open questions

1. **Finding the Pi.** If a school blocks `.local` names, how does a student learn the IP address with no screen attached?
