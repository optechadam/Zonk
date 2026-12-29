# Drivers

How each kind of part is described once, so a new kind needs one Rust file and a module file instead of edits across six crates. How Zonk is built is in [architecture.md](architecture.md), and module files are under [Modules](architecture.md#modules).

Status: built. Every item under [Work items](#work-items) is done, and the steps to add a new kind of part are in [architecture.md](architecture.md#adding-a-new-kind-of-part). Each kind of part has its driver file in `crates/zonk-modules/src/drivers/`, which reads its settings, lists the actions its blocks may use and connects it. Each driver declares its readings, with how the live view shows them and, for a number, its range, and its commands, with the values each takes, the range of each number and the command that undoes it. Every block follows one of the engine's patterns, `Pattern` in `crates/zonk-engine/src/catalog.rs`: Give and Remembered for values, When for events, and Do, For a time, Tune and Morse for steps. So the engine knows no kind of part by name. A driver's action is its name, its pattern and the slots its words must have: the engine's own slots and the inputs the driver declares, `Slot::Input`. The slots after the socket fill the command's values in order. A number's range stays with the command it is sent with, so an input only says where it starts. Zonk checks every driver before it reads the module files, with `Modules::read_with`, and refuses one that doesn't agree with itself, with every module file that uses it. A test in `crates/zonk-web/tests/api/new_part.rs` adds a driver that only it knows and a module file for it, and its blocks appear in `GET /api/blocks`, run on the in-memory board, fire their event and are made safe, with no other change. Another test checks the table of signal types in `architecture.md` against the drivers. A driver can offer standard blocks, `StandardBlock`, with `{part}` where the signal's name goes; a module file takes them with `standard = ["signal"]`, and the analog driver offers its level and event blocks. A part with one pin and no other setting reads it with `one_pin`, or `one_timed_pin` for one that only the PWM socket's first wire can drive, and `check_part` checks that a part does every command its driver declares.

## Why

Today one kind of part is spread over five lists in four crates:

| List | Crate | What it says |
|---|---|---|
| `Signal` and `SignalFile` | `zonk-modules` | The `type` in a module file and its settings, its kind of socket, and which actions its blocks may `use` |
| `Action` and `Slot` | `zonk-engine` catalog | What each block does, its shape, and the slots in its words |
| `Does`, `Act` and `Reading` | `zonk-engine` | How a block runs, what it tells the part, and what the part reads |
| `Kind` | `zonk-runner` | Which board method connects it, and which `Act` calls which driver method |
| `Slot` rendering | `zonk-web` | How each slot looks in the editor |

The servo touched all of them, about 16 edits in 6 crates. Most of those edits say the same thing again in another crate's words. The compiler catches a missed one, which is good, but the cost falls on every new part, and three more are planned: the brightness of a PWM light (#178), the buzzer on hardware PWM (#128) and the thermal camera.

## What stays the same

Nobody using Zonk sees a change.

- Module files keep `schema = 1`. Every `type`, setting and `use` they accept now still works, so extra module files on SD cards keep working.
- Saved projects open and run unchanged. Block types such as `mod:servo:turn`, field names such as `DEGREES`, and the words of every block stay as they are.
- What a run does, what it prints and every error message stay the same.
- The board traits in `zonk-board` (`Output`, `Input`, `Tone`, `Sensor`, `Screen`, `Servo`, `Strip`) and the drivers in `zonk-hat` stay as they are. Touching hardware is still their job.
- The engine stays independent of hardware.

## The design

### A driver

A driver is one kind of part, in one Rust file. It says, as data, everything the other crates need to know, and it holds the code that talks to the board. These are short forms of the types in `crates/zonk-modules/src/drivers.rs`; the code has the rest.

```rust
pub struct Driver {
    /// The `type` of its signals in a module file, such as `analog`.
    pub kind: Cow<'static, str>,
    /// The kind of socket it goes in.
    pub socket: SocketKind,
    /// What its parts read, in the order `Part::read` gives them. A part that reads nothing has none.
    pub readings: Cow<'static, [Field]>,
    /// What its parts can be told, by `Part::act`.
    pub commands: Cow<'static, [Command]>,
    /// What a block can `use` it for. See "Block patterns" below.
    pub actions: Cow<'static, [Action]>,
    /// The blocks a module file gets with `standard = ["signal"]`.
    pub standard: Cow<'static, [StandardBlock]>,
    /// Reads a signal's settings from its module file.
    pub read: ReadSettings,
}

/// Reads a signal's settings, as its module file gives them without `type`, with the signal's
/// name for faults.
pub type ReadSettings = fn(&str, toml::Table) -> Result<Box<dyn Signal>, Fault>;

/// One signal of a module, read from its file and ready to connect.
pub trait Signal: fmt::Debug + Send + Sync {
    /// The wire of the socket it uses.
    fn wire(&self) -> Wire;
    /// Whether its settings let it do this action. Yes, unless the driver says otherwise.
    fn can(&self, action: &str) -> bool;
    /// Connects it to the board, at this place, called `socket` in messages.
    fn connect(&self, board: &dyn Board, place: &Place, socket: String)
        -> Result<Box<dyn Part>, HardwareError>;
}

/// A connected part. Each driver has its own, holding what it keeps, such as a strip's colors.
pub trait Part: Send {
    /// Its socket, for messages.
    fn socket(&self) -> &str;
    /// Does one of its driver's commands, with the values the engine checked.
    fn act(&mut self, act: Act) -> Result<(), ZonkError>;
    /// Its latest reading. A part that reads nothing keeps the default, which is an error.
    fn read(&mut self) -> Result<Reading, ZonkError>;
    /// Whether it reads the world, as a button does. No, unless the part says so.
    fn is_sensor(&self) -> bool;
    /// Turns it off, makes it quiet or lets it go limp, as a run ends. Nothing, by default.
    fn make_safe(&mut self) -> Result<(), HardwareError>;
}
```

`Act` and `Reading` are in `crates/zonk-engine/src/world.rs`. An `Act` is a command's name, such as `turn`, and its values, each already checked against the type and range the command takes. A `Reading` is `NotReady` before the part has answered for the first time, or `Ready` with one value for each of the driver's `readings`, in their order.

A command has a name, the types of the values it takes, and the command that undoes it, if any. Undoing is what the engine sends when a note ends or a run stops using the part:

| Driver | Commands | Undone by |
|---|---|---|
| `digital_out` | `set(boolean)` | `set(false)` |
| `tone` | `tone(number)`, `quiet` | `quiet` |
| `text_screen` | `show(number, string)`, `color(number, number, number)`, `clear` | `clear` |
| `servo` | `turn(number)`, `relax` | `relax` |
| `led_strip` | `set_led(number, number, number, number)`, `set_all(number, number, number)`, `off` | `off` |
| `pwm_out` | `dim(number)` | `dim(0)` |

Readings work the same way: `digital_in` and `digital_out` read `on` (boolean), `pulse_echo` reads `centimeters`, `analog` reads `level`, and `dht` reads `celsius` and `humidity`. A number reading also declares its range, such as 0 to 100 for a level, and how far it must go back past a "when" block's limit before that block can start again. A "when" block's limit is kept inside that range, and the editor offers only numbers in it.

Every name and list a driver declares is a `Cow<'static, …>`: borrowed or owned. A driver that comes with Zonk is a constant, so it writes each one as `Borrowed("turn")` or `Borrowed(&[…])`. A driver made while Zonk runs, such as one for a part that a file describes, owns its `String`s and `Vec`s instead. `Modules::read_with` takes either and keeps its own copy, so a driver need not outlive the modules read with it. A test in `crates/zonk-modules/src/file.rs`, `a_driver_made_while_zonk_runs_reads_module_files_and_runs_its_part`, builds one that way. What a block says before anything was sent is owned too; every part shares one code for it, `not_sent_yet`, since an error's code is fixed.

All the drivers are listed in one table, `DRIVERS`, in `crates/zonk-modules/src/drivers.rs`, with one file for each in `crates/zonk-modules/src/drivers/`. When Zonk reads a module file, a signal's `type` picks the driver, and the driver's `read` reads the rest of its settings into a `Signal`, refusing a setting it doesn't know. A part whose only setting is its pin uses `one_pin` as its `read`, with the function that connects it. A signal can turn down an action its driver offers, as a screen without a backlight turns down `color`.

When a project runs, the runner, `Connected::new` in `crates/zonk-runner/src/connect.rs`, finds each signal the project uses, places it at its socket and the signal's wire, connects it with `Signal::connect`, and keeps the `Part` with its driver's `readings`. A block that sends a command calls `Part::act`. A value block reads its part with `Part::read` when it runs, and the engine reads the part of every "when" block each tick; `NotReady` makes a value block wait for the next tick. The live view shows the readings of each part whose `is_sensor` says yes. When the run ends, every part is made safe with `make_safe`. The old `Kind` and `SignalFile` are gone, and `Signal` is now the trait above.

### Block patterns

What a block *does* stays the engine's job, because that's where the timing, the types and the debugger live. But it no longer depends on the kind of part. The engine has a small, fixed set of patterns, and each driver's actions are built from them:

| Pattern | What it does | Used by now |
|---|---|---|
| Give | Gives one reading as a value, rounded, in the unit picked in the block's units slot if it has one | `is_on`, `distance`, `level`, `temperature`, `humidity` |
| Remembered | Gives the last value this run sent with a command | servo `angle` |
| When | Starts a script when a reading turns true, or goes above or below a limit | `turned_on`, `closer_than`, `passes` |
| Do | Sends a command now. It stays in effect until the part is undone | `set`, `start`, `stop`, `show`, `clear`, `color`, `turn`, `set_led`, `set_all`, `off`, `dim` |
| For a time | Sends a command, waits the seconds given, then undoes it | `play` |
| Tune | Plays a tune with a command that takes a pitch | `tune` |
| Morse | Sends Morse code with a command for "on" | buzzer and light `morse` |

An action is a name, a pattern and the slots its words must have. It is a tuple in `crates/zonk-modules/src/drivers.rs`, and `Pattern` and `Slot` are in `crates/zonk-engine/src/catalog.rs`:

```rust
/// One thing a block can `use` a part for: the name after the dot, what it does, and the slots
/// its words must have.
pub type Action = (Cow<'static, str>, Pattern, Cow<'static, [Slot]>);

// The servo's "turn", in crates/zonk-modules/src/drivers/servo.rs.
(
    Borrowed("turn"),
    Pattern::Do(Do { command: Borrowed("turn") }),
    Borrowed(&[Slot::Socket, DEGREES]),
)
```

Each pattern holds what it needs from the driver. Give and When name a reading by its place in `readings`, counted from 0. Do, For a time, Tune and Morse name the command they send, and Remembered the command whose last value it gives. The slots that give a value, the driver's inputs and a note, fill the command's values in order, so `DEGREES`, an input, fills the one number `turn` takes.

The shape of the block comes from the pattern: Give gives a value of its reading's type and Remembered one of the type its command takes, When is an event, and the rest are steps. So the typed checks the compiler makes on a project now work for any driver: a "turn servo" block still only takes a number, because `turn` takes a number.

A new kind of part uses the patterns that exist. Only a part that needs truly new behavior, such as playing a sound file, adds a pattern, and that's a change to the language, which should be rare and deliberate.

### Inputs

Slots that mean something to a pattern stay in the engine: `socket`, `compare`, `limit`, `seconds`, `note`, `tune` and `code`. Every other value a block sends is an input that its driver declares, `Input` in `crates/zonk-engine/src/catalog.rs`:

```rust
pub struct Input {
    /// Its name between braces in a module file, such as `degrees`.
    pub name: Cow<'static, str>,
    /// The name the editor gives its socket or list, such as `DEGREES`.
    pub field: Cow<'static, str>,
    pub kind: InputKind,
}

pub enum InputKind {
    /// A socket for a number block, which starts holding this number.
    Number { start: f64 },
    /// A socket for a block of any type, sent as text, such as the screen's TEXT.
    Text { start: Cow<'static, str> },
    /// A list to pick from, such as the screen's LINE: the words shown, the name a project
    /// keeps, and the value sent.
    Choice(Cow<'static, [Choice]>),
}
```

How far a number may go is the range of the command value it fills: past an end it goes to the nearer end quietly, as colors do, or goes there and says so once a run, as the servo does, with the driver's words. The editor draws any declared input the same way, so `zonk-web` needs no change for a new part. On or off, degrees, hz, LED, red, green, blue, line and text are declared inputs now, with the field names and starting values they always had, so saved projects read as they did. The driver check makes sure each input has a name and field of its own that no engine slot has, that a list has choices of one type with names of their own, that a number starts inside its range, and that only a block that sends a command has inputs.

### Units

A reading has one unit of its own, the one its part reads in: centimeters for the distance sensor, degrees Celsius for the DHT11. A driver that wants its blocks to offer more declares them in a units slot, `Slot::Units`, and puts that slot in the actions that use it:

```rust
const UNIT: Slot = Slot::Units(Units {
    name: Borrowed("unit"),
    field: Borrowed("UNIT"),
    units: Borrowed(&[
        Unit { id: Borrowed("cm"), shown: Borrowed("cm"), change: None },
        Unit { id: Borrowed("in"), shown: Borrowed("inches"), change: Some(INCHES) },
    ]),
});

const INCHES: Change = Change { times: 1.0, over: 2.54, plus: 0.0 };
```

- `name` is what a module file writes between braces, `{unit}`, and `field` is the name of the list in a saved project.
- Each unit has the `id` a saved project keeps, the words `shown` in the list, and its `change`. The first unit is the one a new block starts with. The part's own unit has no change.
- A `Change` is the reading times `times`, over `over`, plus `plus`. Degrees Fahrenheit are `times: 1.8, over: 1.0, plus: 32.0`. It has a number to divide by so that a change is written with the number people know, 2.54 centimeters in an inch, and comes out exactly.
- A Give block gives its reading in the unit picked. A When block that waits for a number to pass a limit reads its limit in that unit, and changes it back into the part's own before it compares. The editor is sent the reading's range changed into each unit, rounded to a tenth, and keeps the limit's number box inside the range of the unit picked.
- Only those two kinds of block may have a units slot, and only one. The driver check refuses a slot named like one of the engine's, a slot with no units, two units with the same `id`, and a change that can't be undone, such as one that multiplies by 0.

The engine names no unit of its own. The distance blocks keep their `UNIT` field with `cm` and `in`, and the temperature blocks their `SCALE` field with `C` and `F`, so saved projects read as they did. How a reading is shown live is separate: each `Shown` of a reading names its own change, if any.

## What replaces the compiler's checks

Today, forgetting a case is a compile error. With tables, these checks take its place, and each is a test that runs in CI. The first is also checked when Zonk starts, so a mistake in a driver is found before any project runs.

1. **Each driver agrees with itself.** Every action points at a reading or command that exists, its inputs fill that command's values with the right types and in order, no slot appears twice, and every command it can undo with exists.
2. **The blocks are the same as before.** A stored copy of the block definitions for every built-in module, as `GET /api/blocks` sends them, must match. It's taken before the first change, so saved projects are proven safe at each step.
3. **Every block does what it did.** A test runs each built-in module block once on the in-memory board and checks what the board was told and what values came back, against a stored copy taken before the first change.
4. **The docs list every driver.** A test checks that the table of signal types in `architecture.md` names every driver and every action.

## Work items

Each is one pull request with its own tests, in the "Device capabilities" milestone, tracked in #38. Checks 2 and 3 come first, so every later step proves that nothing changed.

1. **Store the blocks and what they do, before changing them** (#288, `tests-tooling`, S). Checks 2 and 3 above.
2. **A module file's type names a driver** (#47, L). The `Driver` table and the `Part` trait, one file for each of the nine kinds there were then (`pwm_out`, the tenth, came later), with their tests moved from `connect.rs`. `Kind` and `SignalFile` are gone, and so is the old `Signal`, whose name the trait for a read signal now has. Actions still map to the old `Action` enum for now. Check 1, as far as it applies. Depends on #288.
3. **Value blocks give a reading** (#289, M). The Give and Remembered patterns. `Reading` becomes the driver's declared readings. Depends on #47.
4. **Event blocks wait for a reading** (#290, M). The When pattern. The engine's sensor triggers work on any number or boolean reading. Depends on #289.
5. **Step blocks send a command** (#291, L). The Do pattern, and `Act` becomes a command with values. The engine undoes a part with the command its driver declares. Ranges move to the drivers' inputs. Depends on #47.
6. **Timed blocks send a command for a while** (#292, M). The For a time, Tune and Morse patterns. The `Action` enum is gone. Depends on #290 and #291.
7. **Drivers declare their own inputs** (#293, M). Plain inputs move out of `Slot`, and `zonk-web` draws them from the declaration. Depends on #292.
8. **A new kind of part needs one file** (#294, S). A test adds a driver and a module file that aren't built in, and the part shows up in `GET /api/blocks`, runs, and is made safe, with nothing else changed. Check 4. Depends on #293.
9. **A driver offers standard blocks** (#114, M). A module file can take its driver's usual blocks instead of writing each one, so the four analog modules stop repeating the same blocks. Depends on #293.
10. **Write down how to add a new kind of part** (#48, S). The checklist in `architecture.md`, under [Adding a new kind of part](architecture.md#adding-a-new-kind-of-part): a board method and its drivers if the hardware is new, the driver file, its line in `DRIVERS`, the module file, and its row in the docs table. Depends on #294.

After these, the brightness of a PWM light (#178) is the first new part built this way.

## Decisions and questions left

- **Decided:** the drivers live in `zonk-modules`, which already reads module files and knows sockets and wires. Connecting through the board traits is still "in the board's terms", which is that crate's job, and it needs no new crate.
- **The wording of standard blocks** (item 9). The light, moisture and sound sensors take the analog driver's standard blocks, which give them the words they had, such as "light level". The knob words its blocks its own way, "knob position", so it writes them out; no block's words changed.
