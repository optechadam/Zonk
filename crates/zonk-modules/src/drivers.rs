//! One driver for each kind of part: the `type` of a signal in a module file. A driver reads its
//! settings, says what blocks can do with the part, and connects it to the board.

use std::{borrow::Cow, fmt, sync::Arc};

use serde::de::DeserializeOwned;
use zonk_board::{Board, HardwareError, Place, SocketKind, Wire};
use zonk_engine::{
    Act, Command, Drawer, Field, Input, InputKind, Param, Past, Pattern, Places, Range, Reading,
    Slot, Type, Value,
};
use zonk_errors::ZonkError;

use crate::error::Fault;

mod analog;
mod dht;
mod digital_in;
mod digital_out;
mod led_strip;
mod pulse_echo;
mod pwm_out;
mod servo;
mod text_screen;
mod tone;

/// Every kind of part that comes with Zonk. A test can read module files with these and a
/// driver of its own, with [`Modules::read_with`](crate::Modules::read_with).
pub const DRIVERS: [&Driver; 10] = [
    &digital_out::DRIVER,
    &digital_in::DRIVER,
    &tone::DRIVER,
    &pulse_echo::DRIVER,
    &analog::DRIVER,
    &dht::DRIVER,
    &text_screen::DRIVER,
    &servo::DRIVER,
    &led_strip::DRIVER,
    &pwm_out::DRIVER,
];

/// Reads a signal's settings, as its module file gives them without `type`, with the signal's
/// name for faults.
pub type ReadSettings = fn(&str, toml::Table) -> Result<Box<dyn Signal>, Fault>;

/// One thing a block can `use` a part for: the name after the dot, what it does, and the slots
/// its words must have.
pub type Action = (Cow<'static, str>, Pattern, Cow<'static, [Slot]>);

/// One kind of part. Its names and lists are borrowed in a driver that comes with Zonk, which is
/// written as a constant, and owned in one that is made while Zonk runs.
#[derive(Debug, Clone)]
pub struct Driver {
    /// The `type` of its signals in a module file, such as `analog`.
    pub kind: Cow<'static, str>,
    /// The kind of socket it goes in.
    pub socket: SocketKind,
    /// What its parts read, in the order [`Part::read`] gives them. A part that reads nothing has
    /// none.
    pub readings: Cow<'static, [Field]>,
    /// What its parts can be told, by [`Part::act`].
    pub commands: Cow<'static, [Command]>,
    /// What a block can `use` it for: the name after the dot, what it does, and the slots its
    /// words must have. A block that sends a command fills its values from the slots after the
    /// socket, in this order.
    pub actions: Cow<'static, [Action]>,
    /// The blocks a module file gets when it takes this part's standard blocks, so files for
    /// parts of this kind don't each write them out.
    pub standard: Cow<'static, [StandardBlock]>,
    /// Reads a signal's settings, as its module file gives them without `type`, with the
    /// signal's name for faults.
    pub read: ReadSettings,
}

/// A block a driver offers every module file that takes its standard blocks, with
/// `standard = ["signal"]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandardBlock {
    /// Its ID in the module, so its type is `mod:<module>:<id>`.
    pub id: Cow<'static, str>,
    /// The drawer it is in.
    pub drawer: Drawer,
    /// Its words and slots, with [`PART`] where the signal's name goes.
    pub text: Cow<'static, str>,
    /// The action it uses.
    pub action: Cow<'static, str>,
}

/// Where the signal's name goes in a standard block's words.
pub const PART: &str = "{part}";

impl Driver {
    /// What a block can do with this part, and the slots its words must have.
    pub(crate) fn action(
        &self,
        signal: &dyn Signal,
        name: &str,
    ) -> Option<(&Pattern, &Cow<'static, [Slot]>)> {
        let found = self.actions.iter().find(|(action, _, _)| action == name);
        found
            .filter(|_| signal.can(name))
            .map(|(_, action, slots)| (action, slots))
    }
}

/// One part of a color, a whole number from 0 to 255. A number past either end goes to it quietly.
pub(crate) const COLOR_PART: Param = Param {
    kind: Type::Number,
    range: Some(Range {
        least: 0.0,
        most: 255.0,
        past: Past::Quietly,
    }),
    places: Places::Whole,
};

/// An input for a number, which starts holding `start`.
pub(crate) const fn number_input(name: &'static str, field: &'static str, start: f64) -> Slot {
    Slot::Input(Input {
        name: Cow::Borrowed(name),
        field: Cow::Borrowed(field),
        kind: InputKind::Number { start },
    })
}

// The colors start as a blue, so the first try shows that the numbers mix.
/// How much red, for a screen or a strip.
pub(crate) const RED: Slot = number_input("red", "RED", 0.0);
/// How much green, for a screen or a strip.
pub(crate) const GREEN: Slot = number_input("green", "GREEN", 128.0);
/// How much blue, for a screen or a strip.
pub(crate) const BLUE: Slot = number_input("blue", "BLUE", 255.0);

/// One signal of a module, read from its file and ready to connect.
pub trait Signal: fmt::Debug + Send + Sync {
    /// The wire of the socket it uses. A part on the bus is found by its address, so it says
    /// the first.
    fn wire(&self) -> Wire;

    /// Whether its settings let it do this action, which its driver offers.
    fn can(&self, _action: &str) -> bool {
        true
    }

    /// Connects it to the board, at this place, called `socket` in messages.
    ///
    /// # Errors
    ///
    /// What the board says, such as `SocketBusy`.
    fn connect(
        &self,
        board: &dyn Board,
        place: &Place,
        socket: String,
    ) -> Result<Box<dyn Part>, HardwareError>;
}

/// A connected part, which a running project tells what to do and reads.
pub trait Part: Send {
    /// Its socket, for messages.
    fn socket(&self) -> &str;

    /// Does one of its driver's commands, with the values the engine checked against what the
    /// command takes.
    ///
    /// # Errors
    ///
    /// What the board says, or that this part can't do it.
    fn act(&mut self, act: Act) -> Result<(), ZonkError>;

    /// Its latest reading.
    ///
    /// # Errors
    ///
    /// What the board says, or that this part reads nothing.
    fn read(&mut self) -> Result<Reading, ZonkError> {
        Err(wrong_part(self.socket()))
    }

    /// Whether it reads the world, so the live view shows its readings.
    fn is_sensor(&self) -> bool {
        false
    }

    /// Turns it off, makes it quiet or lets it go limp, as a run ends.
    ///
    /// # Errors
    ///
    /// What the board says.
    fn make_safe(&mut self) -> Result<(), HardwareError> {
        Ok(())
    }
}

/// The built-in driver for signals of this `type`, for tests.
#[cfg(test)]
pub(crate) fn driver(kind: &str) -> Option<&'static Driver> {
    DRIVERS.into_iter().find(|driver| driver.kind == kind)
}

/// Reads a signal from its module file: its `type` picks the driver, which reads the rest.
pub(crate) fn read_signal(
    drivers: &Drivers,
    name: &str,
    mut settings: toml::Table,
) -> Result<(Arc<Driver>, Box<dyn Signal>), Fault> {
    let kind = match settings.remove("type") {
        Some(toml::Value::String(kind)) => kind,
        Some(other) => {
            let found = other.type_str();
            return Err(not_toml(
                name,
                &format!("invalid type: {found}, expected a string for `type`"),
            ));
        }
        None => return Err(not_toml(name, "missing field `type`")),
    };
    let Some(driver) = drivers.find(&kind) else {
        if let Some((_, why)) = drivers.refused.iter().find(|(refused, _)| *refused == kind) {
            return Err(Fault::BrokenDriver {
                signal: name.to_owned(),
                kind,
                why: why.clone(),
            });
        }
        let known: Vec<String> = drivers
            .good
            .iter()
            .map(|driver| format!("`{}`", driver.kind))
            .collect();
        return Err(not_toml(
            name,
            &format!(
                "unknown variant `{kind}`, expected one of {}",
                known.join(", ")
            ),
        ));
    };
    let signal = (driver.read)(name, settings)?;
    Ok((Arc::clone(driver), signal))
}

/// Reads a driver's own settings with serde, which says what is missing or unknown, and which
/// setting is wrong.
pub(crate) fn settings<T: DeserializeOwned>(name: &str, settings: toml::Table) -> Result<T, Fault> {
    serde_path_to_error::deserialize(toml::Value::Table(settings)).map_err(|error| {
        let path = error.path().to_string();
        let said = error.into_inner();
        if path == "." {
            not_toml(name, said.message())
        } else {
            not_toml(name, &format!("{path}: {}", said.message()))
        }
    })
}

/// The wire a pin names. `BadPin` for a pin that isn't 1 or 2.
pub(crate) fn wire(name: &str, pin: u8) -> Result<Wire, Fault> {
    match pin {
        1 => Ok(Wire::First),
        2 => Ok(Wire::Second),
        _ => Err(Fault::BadPin {
            signal: name.to_owned(),
            pin,
        }),
    }
}

/// The wire a pin names, for a part that needs the Pi's own timing, such as a servo: only the
/// PWM socket's first wire has it. `BadPin` for a pin that isn't 1 or 2, and `OnlyFirstPin` for
/// pin 2.
pub(crate) fn timed_wire(name: &str, pin: u8) -> Result<Wire, Fault> {
    match wire(name, pin)? {
        Wire::First => Ok(Wire::First),
        Wire::Second => Err(Fault::OnlyFirstPin {
            signal: name.to_owned(),
        }),
    }
}

/// Connects a part to the board, at this place, called by this socket's name in messages.
pub type Connect = fn(&dyn Board, &Place, String) -> Result<Box<dyn Part>, HardwareError>;

/// Reads the settings of a part with one pin and nothing else: `pin`, which is 1 or 2. Most
/// kinds of part are like this, so a driver gives this as its [`Driver::read`] with the function
/// that connects its part, and writes no settings of its own:
/// `read: |name, table| one_pin("Lamp", name, table, connect)`.
///
/// `what` is what the signal is called when it is printed for troubleshooting, such as `Lamp`,
/// and `name` is the signal's name in its module file, for faults.
///
/// # Errors
///
/// `NotToml` for a missing pin or a setting that isn't `pin`, and `BadPin` for a pin that isn't
/// 1 or 2.
pub fn one_pin(
    what: &'static str,
    name: &str,
    table: toml::Table,
    connect: Connect,
) -> Result<Box<dyn Signal>, Fault> {
    read_one_pin(what, name, table, connect, wire)
}

/// Reads the settings of a part with one pin and nothing else, as [`one_pin`] does, for a part
/// that needs the Pi's own timing, such as a servo. Only the PWM socket's first wire has it, so
/// the pin must be 1.
///
/// # Errors
///
/// As [`one_pin`], and `OnlyFirstPin` for pin 2.
pub fn one_timed_pin(
    what: &'static str,
    name: &str,
    table: toml::Table,
    connect: Connect,
) -> Result<Box<dyn Signal>, Fault> {
    read_one_pin(what, name, table, connect, timed_wire)
}

/// Reads `pin`, and nothing else, into the wire `wire_of` gives for it.
fn read_one_pin(
    what: &'static str,
    name: &str,
    table: toml::Table,
    connect: Connect,
    wire_of: fn(&str, u8) -> Result<Wire, Fault>,
) -> Result<Box<dyn Signal>, Fault> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct File {
        pin: u8,
    }
    let file: File = settings(name, table)?;
    Ok(Box::new(OnePin {
        what,
        wire: wire_of(name, file.pin)?,
        connect,
    }))
}

/// A signal whose only setting is its pin.
struct OnePin {
    what: &'static str,
    wire: Wire,
    connect: Connect,
}

/// Printed as its driver would print a signal of its own, such as `Lamp { wire: First }`.
impl fmt::Debug for OnePin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(self.what).field("wire", &self.wire).finish()
    }
}

impl Signal for OnePin {
    fn wire(&self) -> Wire {
        self.wire
    }

    fn connect(
        &self,
        board: &dyn Board,
        place: &Place,
        socket: String,
    ) -> Result<Box<dyn Part>, HardwareError> {
        (self.connect)(board, place, socket)
    }
}

fn not_toml(name: &str, said: &str) -> Fault {
    Fault::NotToml(format!("signal {name}: {said}"))
}

/// What a part says when a block asks it for something it can't do, or there is no such part.
pub(crate) fn wrong_part(socket: &str) -> ZonkError {
    HardwareError::PinFailed {
        socket: socket.to_owned(),
        detail: "no such part, or it can't do that".into(),
    }
    .into()
}

/// The drivers Zonk can use, and the ones it refused, each with why.
#[derive(Debug, Default)]
pub(crate) struct Drivers {
    /// The ones that agree with themselves, in order.
    pub(crate) good: Vec<Arc<Driver>>,
    /// The `type` of each one refused, and what is wrong with it.
    pub(crate) refused: Vec<(String, String)>,
}

impl Drivers {
    /// Checks each driver, as Zonk does before it reads any module file, so a driver that
    /// doesn't agree with itself is refused before a project can use it. A second driver for
    /// the same `type` is refused too. Each good one is copied, so one made while Zonk runs need
    /// not outlive the modules read with it.
    pub(crate) fn sort(drivers: &[&Driver]) -> Self {
        let mut sorted = Self::default();
        for &driver in drivers {
            let taken = sorted.good.iter().any(|good| good.kind == driver.kind);
            let checked = if taken {
                Err(format!("another driver is for {}", driver.kind))
            } else {
                check_driver(driver)
            };
            match checked {
                Ok(()) => sorted.good.push(Arc::new(driver.clone())),
                Err(why) => sorted.refused.push((driver.kind.to_string(), why)),
            }
        }
        sorted
    }

    /// The driver for signals of this `type`.
    fn find(&self, kind: &str) -> Option<&Arc<Driver>> {
        self.good.iter().find(|driver| driver.kind == kind)
    }
}

/// What is wrong with the list of drivers, if anything: two with the same `type`, or one that
/// doesn't agree with itself.
#[cfg(test)]
pub(crate) fn check(drivers: &[&Driver]) -> Result<(), String> {
    use std::collections::BTreeSet;

    let mut kinds = BTreeSet::new();
    for driver in drivers {
        if !kinds.insert(driver.kind.as_ref()) {
            return Err(format!("two drivers are for {}", driver.kind));
        }
        check_driver(driver)?;
    }
    Ok(())
}

/// What is wrong with one driver, if anything: an action or command it offers twice, a command
/// that doesn't fit what undoes it or its range, or an action that doesn't fit the driver's
/// readings, commands or slots. The words name the driver and the action or command.
pub(crate) fn check_driver(driver: &Driver) -> Result<(), String> {
    use std::collections::BTreeSet;

    let mut commands = BTreeSet::new();
    for command in driver.commands.iter() {
        if !commands.insert(command.name.as_ref()) {
            return Err(format!("{} has two {} commands", driver.kind, command.name));
        }
        check_command(driver, command)
            .map_err(|why| format!("{} {}: {why}", driver.kind, command.name))?;
    }
    let mut actions = BTreeSet::new();
    for (name, action, slots) in driver.actions.iter() {
        if !actions.insert(name.as_ref()) {
            return Err(format!("{} offers {name} twice", driver.kind));
        }
        check_action(driver, action, slots)
            .map_err(|why| format!("{} {name}: {why}", driver.kind))?;
    }
    let mut standard = BTreeSet::new();
    for block in driver.standard.iter() {
        if !standard.insert(block.id.as_ref()) {
            return Err(format!(
                "{} offers standard {} twice",
                driver.kind, block.id
            ));
        }
        check_standard(driver, block)
            .map_err(|why| format!("{} standard {}: {why}", driver.kind, block.id))?;
    }
    Ok(())
}

/// What is wrong with one of a driver's standard blocks, if anything: it must use an action the
/// driver offers, go in a drawer for modules, and have words that name the part and have that
/// action's slots.
fn check_standard(driver: &Driver, block: &StandardBlock) -> Result<(), String> {
    crate::file::check_id(&block.id).map_err(|fault| fault.to_string())?;
    let action = driver
        .actions
        .iter()
        .find(|(name, _, _)| *name == block.action);
    let Some((_, _, slots)) = action else {
        return Err(format!("there is no {} action", block.action));
    };
    if !block.drawer.holds_modules() {
        return Err(format!(
            "the {} drawer doesn't hold modules",
            block.drawer.id()
        ));
    }
    if !block.text.contains(PART) {
        return Err(format!(
            "its words don't say where the part's name goes with {PART}"
        ));
    }
    crate::file::parts_of(&block.text.replace(PART, "part"), slots)
        .map(|_| ())
        .map_err(|fault| fault.to_string())
}

/// What is wrong with one of a driver's commands, if anything.
fn check_command(driver: &Driver, command: &Command) -> Result<(), String> {
    for param in command.takes.iter() {
        let Some(range) = &param.range else {
            continue;
        };
        // An end that isn't a number compares as neither more nor less, and would make `clamp`
        // panic when a block sends the command.
        let ends = range.least.partial_cmp(&range.most);
        if param.kind != Type::Number || ends.is_none_or(std::cmp::Ordering::is_gt) {
            return Err(format!("{range:?} isn't a range of numbers"));
        }
        if let Past::Says(words) = &range.past
            && (!words.contains("{went}") || !words.contains("{asked}"))
        {
            return Err(format!("\"{words}\" doesn't say where it went instead"));
        }
    }
    let Some(undo) = &command.undo else {
        return Ok(());
    };
    let undone_by = driver
        .commands
        .iter()
        .find(|found| found.name == undo.command);
    let Some(undone_by) = undone_by else {
        return Err(format!("there is no {} command to undo it", undo.command));
    };
    let fits = undo.values.len() == undone_by.takes.len()
        && undo
            .values
            .iter()
            .zip(undone_by.takes.iter())
            .all(|(value, param)| value.kind() == param.kind);
    if !fits {
        let values: Vec<String> = undo.values.iter().map(Value::to_string).collect();
        return Err(format!(
            "{} doesn't take [{}] to undo it",
            undo.command,
            values.join(", ")
        ));
    }
    Ok(())
}

/// The type of the value a slot gives a command, if it gives one.
fn gives(slot: &Slot) -> Option<Type> {
    match slot {
        Slot::Input(input) => input.gives(),
        Slot::Note => Some(Type::Number),
        Slot::Socket
        | Slot::Code
        | Slot::Seconds
        | Slot::Tune
        | Slot::Limit
        | Slot::Compare
        | Slot::Units(_) => None,
    }
}

/// What is wrong with a block's inputs, if anything. Each has a name of its own that no pattern
/// slot has, a field of its own, and a list has choices of one type with names of their own.
fn check_inputs(action: &Pattern, slots: &[Slot]) -> Result<(), String> {
    let inputs: Vec<&Input> = slots
        .iter()
        .filter_map(|slot| match slot {
            Slot::Input(input) => Some(input),
            _ => None,
        })
        .collect();
    if !inputs.is_empty() && !matches!(action, Pattern::Do(_) | Pattern::ForATime(_)) {
        return Err("only a block that sends a command has inputs".into());
    }
    let lower =
        |name: &str| !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    let mut names = Vec::new();
    let mut fields = Vec::new();
    for input in inputs {
        let name = input.name.as_ref();
        if !lower(name) {
            return Err(format!(
                "the input {name:?} isn't named with small letters and _"
            ));
        }
        let capitals = !input.field.is_empty()
            && input
                .field
                .chars()
                .all(|c| c.is_ascii_uppercase() || c == '_');
        if !capitals {
            return Err(format!("the input {name}'s field isn't in capitals"));
        }
        let engine_s =
            |slot: &Slot| slot.name() == name || slot.name().to_uppercase() == input.field;
        if Slot::ALL.iter().any(engine_s) {
            return Err(format!(
                "the input {name} is named like a slot the engine has"
            ));
        }
        if names.contains(&name) || fields.contains(&input.field.as_ref()) {
            return Err(format!("the input {name} is there twice"));
        }
        names.push(name);
        fields.push(input.field.as_ref());
        if let InputKind::Choice(choices) = &input.kind {
            let Some(first) = choices.first() else {
                return Err(format!("the list {name} has no choices"));
            };
            for (place, choice) in choices.iter().enumerate() {
                if choice.value.kind() != first.value.kind() {
                    return Err(format!("the list {name} has choices of more than one type"));
                }
                if choices
                    .iter()
                    .take(place)
                    .any(|before| before.id == choice.id)
                {
                    return Err(format!("the list {name} has {} twice", choice.id));
                }
            }
        }
    }
    Ok(())
}

/// What is wrong with a block's slot for the unit of its reading, if it has one. Only a block
/// that gives a number reading, or waits for one to pass a limit, has one, and only one. It has
/// a name and a field of its own, and units with names of their own, each of which can be
/// changed back.
fn check_units(driver: &Driver, action: &Pattern, slots: &[Slot]) -> Result<(), String> {
    use zonk_engine::{Watch, When};

    let mut found = slots.iter().filter_map(|slot| match slot {
        Slot::Units(units) => Some(units),
        _ => None,
    });
    let Some(units) = found.next() else {
        return Ok(());
    };
    let name = units.name.as_ref();
    if found.next().is_some() {
        return Err("it has more than one slot for a unit".into());
    }
    let field = match action {
        Pattern::Give(give) => Some(give.field),
        Pattern::When(When {
            field,
            watch: Watch::Passes { .. },
        }) => Some(*field),
        _ => None,
    };
    let number = field
        .and_then(|field| driver.readings.get(field))
        .is_some_and(|field| field.kind == Type::Number);
    if !number {
        return Err(format!(
            "only a block that gives a number reading, or waits for one to pass a limit, has \
             a {name} slot"
        ));
    }
    let lower =
        |name: &str| !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    if !lower(name) {
        return Err(format!(
            "the slot {name:?} isn't named with small letters and _"
        ));
    }
    let capitals = !units.field.is_empty()
        && units
            .field
            .chars()
            .all(|c| c.is_ascii_uppercase() || c == '_');
    if !capitals {
        return Err(format!("the slot {name}'s field isn't in capitals"));
    }
    let taken = |slot: &Slot| slot.name() == name || slot.name().to_uppercase() == units.field;
    if Slot::ALL.iter().any(taken) {
        return Err(format!(
            "the slot {name} is named like a slot the engine has"
        ));
    }
    if units.units.is_empty() {
        return Err(format!("the slot {name} has no units"));
    }
    for (place, unit) in units.units.iter().enumerate() {
        if unit.id.is_empty() || unit.shown.is_empty() {
            return Err(format!("a unit of the slot {name} has no name"));
        }
        if units
            .units
            .iter()
            .take(place)
            .any(|before| before.id == unit.id)
        {
            return Err(format!("the slot {name} has {} twice", unit.id));
        }
        let Some(change) = unit.change else {
            continue;
        };
        let numbers = [change.times, change.over, change.plus];
        if change.times == 0.0 || change.over == 0.0 || numbers.iter().any(|n| !n.is_finite()) {
            return Err(format!("the unit {} can't be changed back", unit.id));
        }
    }
    Ok(())
}

/// What is wrong with one of a driver's actions, if anything.
fn check_action(driver: &Driver, action: &Pattern, slots: &[Slot]) -> Result<(), String> {
    use zonk_engine::{Watch, When};

    let reading = |field: usize| driver.readings.get(field).map(|field| field.kind);
    let needs = |slot: Slot, why: &str| {
        if slots.contains(&slot) {
            Ok(())
        } else {
            Err(format!("{why} a {} slot it hasn't", slot.name()))
        }
    };
    let command = |name: &str| {
        let command = driver.commands.iter().find(|found| found.name == name);
        command.ok_or_else(|| format!("there is no {name} command"))
    };
    let undone = |command: &Command| match &command.undo {
        Some(_) => Ok(()),
        None => Err(format!("nothing undoes {}", command.name)),
    };
    let fills = |command: &Command| fill(command, slots);
    let passes = matches!(
        action,
        Pattern::When(When {
            watch: Watch::Passes { .. },
            ..
        })
    );
    for slot in [Slot::Limit, Slot::Compare] {
        if slots.contains(&slot) && !passes {
            let slot = slot.name();
            return Err(format!(
                "only a block that waits to pass a limit has a {slot} slot"
            ));
        }
    }
    if slots.contains(&Slot::Seconds) && !matches!(action, Pattern::ForATime(_)) {
        return Err("only a block that lasts for a while has a seconds slot".into());
    }
    check_inputs(action, slots)?;
    check_units(driver, action, slots)?;
    match action {
        Pattern::Give(give) => {
            if reading(give.field) != Some(give.gives) {
                return Err(format!("reading {} isn't a {}", give.field, give.gives));
            }
        }
        Pattern::Remembered(remembered) => {
            let sent_by = driver
                .commands
                .iter()
                .find(|command| command.name == remembered.sent_by);
            let Some(sent_by) = sent_by else {
                return Err(format!("there is no {} command", remembered.sent_by));
            };
            if !matches!(&*sent_by.takes, [param] if param.kind == remembered.gives) {
                return Err(format!(
                    "{} doesn't take one {}",
                    remembered.sent_by, remembered.gives
                ));
            }
        }
        Pattern::Do(what) => fills(command(&what.command)?)?,
        Pattern::ForATime(what) => {
            let command = command(&what.command)?;
            undone(command)?;
            needs(Slot::Seconds, "it lasts for")?;
            fills(command)?;
        }
        Pattern::Tune(what) => {
            let command = command(&what.command)?;
            undone(command)?;
            needs(Slot::Tune, "it plays")?;
            if !matches!(&*command.takes, [param] if param.kind == Type::Number) {
                return Err(format!("{} doesn't take one pitch", command.name));
            }
        }
        Pattern::Morse(what) => {
            let command = command(&what.command)?;
            undone(command)?;
            needs(Slot::Code, "it sends")?;
            let fits = what.values.len() == command.takes.len()
                && what
                    .values
                    .iter()
                    .zip(command.takes.iter())
                    .all(|(value, param)| value.kind() == param.kind);
            if !fits {
                return Err(format!("{} doesn't take {:?}", command.name, what.values));
            }
        }
        Pattern::When(when) => match when.watch {
            Watch::TurnsTrue if reading(when.field) != Some(Type::Boolean) => {
                return Err(format!("reading {} isn't a boolean", when.field));
            }
            Watch::TurnsTrue => {}
            Watch::Passes { compare, start } => {
                let field = driver.readings.get(when.field);
                let range = field.filter(|field| field.kind == Type::Number);
                let Some(range) = range.and_then(|field| field.range) else {
                    return Err(format!(
                        "reading {} isn't a number with a range",
                        when.field
                    ));
                };
                if !(range.least..=range.most).contains(&start) {
                    return Err(format!("its limit starts outside {range:?}"));
                }
                needs(Slot::Limit, "it waits to pass")?;
                if compare.is_none() {
                    needs(Slot::Compare, "it chooses above or below with")?;
                }
            }
        },
    }
    Ok(())
}

/// What is wrong with how a step block's slots fill its command's values, if anything. Each slot
/// after the socket, but for how many seconds, gives one value, in order.
fn fill(command: &Command, slots: &[Slot]) -> Result<(), String> {
    let values: Vec<&Slot> = slots
        .iter()
        .filter(|&slot| *slot != Slot::Socket && *slot != Slot::Seconds)
        .collect();
    if values.len() != command.takes.len() {
        return Err(format!(
            "its slots give {} values and {} takes {}",
            values.len(),
            command.name,
            command.takes.len()
        ));
    }
    for (slot, param) in values.into_iter().zip(command.takes.iter()) {
        if gives(slot) != Some(param.kind) {
            return Err(format!(
                "its {} slot doesn't give the {} that {} takes",
                slot.name(),
                param.kind,
                command.name
            ));
        }
        if let Slot::Input(Input {
            name,
            kind: InputKind::Number { start },
            ..
        }) = slot
            && let Some(range) = &param.range
            && !(range.least..=range.most).contains(start)
        {
            return Err(format!("its {name} input starts outside {range:?}"));
        }
    }
    Ok(())
}

/// What the drivers' blocks say when they ask for a value that hasn't been sent yet, for the test
/// that checks every area's errors together.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<zonk_engine::BlockError> {
    let actions = DRIVERS.iter().flat_map(|driver| driver.actions.iter());
    actions
        .filter_map(|(_, action, _)| match action {
            Pattern::Remembered(remembered) => Some(zonk_engine::BlockError::NotSentYet {
                sent_by: remembered.sent_by.clone(),
                says: remembered.not_yet.clone(),
            }),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod testing {
    //! Connecting one part straight from its settings, for the drivers' tests.

    use zonk_board::{MemoryBoard, SocketId};
    use zonk_engine::{Act, Value};

    use super::{DRIVERS, Drivers, Part, read_signal};

    /// A command whose values are these numbers.
    pub(crate) fn numbers(command: &'static str, numbers: &[f64]) -> Act {
        Act::new(
            command,
            numbers.iter().copied().map(Value::number).collect(),
        )
    }

    /// A light or relay told to turn on or off.
    pub(crate) fn set(on: bool) -> Act {
        Act::new("set", vec![Value::Boolean(on)])
    }

    /// Connects a part, written as a module file writes its signal, to a socket of the board.
    pub(crate) fn connect(board: &MemoryBoard, socket: &str, signal: &str) -> Box<dyn Part> {
        let settings: toml::Table = toml::from_str(signal).unwrap();
        let (_, signal) = read_signal(&Drivers::sort(&DRIVERS), "test", settings).unwrap();
        let id: SocketId = socket.parse().unwrap();
        let place = zonk_board::Place::new(id, signal.wire());
        signal.connect(board, &place, socket.into()).unwrap()
    }
}

/// Checks that a connected part does every command its driver declares, and every command that
/// undoes one. Each is sent once, with values inside the ranges the driver declares. A part
/// that answers that it can't do one fails, with words that name the driver and the command.
///
/// [`check_driver`] can't see inside [`Part::act`], so a command that is declared but has no arm
/// there, or an arm with a misspelled name, is found here. A test for a driver outside Zonk can
/// use it too, with a part connected to the in-memory board.
///
/// # Errors
///
/// What to fix, for whoever wrote the driver.
pub fn check_part(driver: &Driver, part: &mut dyn Part) -> Result<(), String> {
    let cant = wrong_part(part.socket());
    let mut send = |command: &Cow<'static, str>, values: Vec<Value>, what: &str| {
        if part.act(Act::new(command.clone(), values)) == Err(cant.clone()) {
            let kind = &driver.kind;
            return Err(format!(
                "`{kind}` declares {what} `{command}`, but its part doesn't do it"
            ));
        }
        Ok(())
    };
    for command in driver.commands.iter() {
        let values = command.takes.iter().map(inside).collect();
        send(&command.name, values, "the command")?;
        if let Some(undo) = &command.undo {
            let what = format!("that `{}` is undone by", command.name);
            send(&undo.command, undo.values.to_vec(), &what)?;
        }
    }
    Ok(())
}

/// A value a command's parameter takes: for a number, the middle of its range.
fn inside(param: &Param) -> Value {
    match param.kind {
        Type::Number => {
            let middle = param.range.as_ref().map_or(1.0, |range| {
                let middle = range.least + (range.most - range.least) / 2.0;
                param.places.round(middle).clamp(range.least, range.most)
            });
            Value::number(middle)
        }
        Type::String => Value::String("a".into()),
        Type::Boolean => Value::Boolean(true),
        Type::List(item) => Value::List(zonk_engine::List::empty(item)),
    }
}

/// What the table of signal types in `docs/architecture.md` leaves out: each driver it doesn't
/// name, and each action of a named driver that its row doesn't list. A row for a type with no
/// driver must say it is not built yet.
#[cfg(test)]
fn missing_from_docs(docs: &str, drivers: &[&Driver]) -> Vec<String> {
    let quoted = |cell: &str| -> Vec<String> {
        cell.split('`')
            .skip(1)
            .step_by(2)
            .map(String::from)
            .collect()
    };
    let rows: Vec<(String, Vec<String>, String)> = docs
        .lines()
        .skip_while(|line| !line.starts_with("| Signal type | Actions |"))
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .filter_map(|line| {
            let mut cells = line.split('|').skip(1);
            let kind = quoted(cells.next()?).into_iter().next()?;
            let actions = quoted(cells.next()?);
            Some((kind, actions, cells.next()?.trim().to_owned()))
        })
        .collect();
    let mut missing = Vec::new();
    for driver in drivers {
        let Some((_, listed, _)) = rows.iter().find(|(kind, _, _)| *kind == driver.kind) else {
            missing.push(driver.kind.to_string());
            continue;
        };
        for (action, _, _) in driver.actions.iter() {
            if !listed.iter().any(|listed| listed == action) {
                missing.push(format!("{} {action}", driver.kind));
            }
        }
    }
    for (kind, _, good_for) in &rows {
        let built = drivers.iter().any(|driver| driver.kind == *kind);
        if !built && !good_for.starts_with("Not built yet") {
            missing.push(format!(
                "{kind} has no driver and doesn't say it is not built yet"
            ));
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use zonk_engine::{Change, Unit, Units};

    use super::*;

    const SET: Pattern = Pattern::Do(zonk_engine::Do {
        command: Cow::Borrowed("set"),
    });

    /// A name that is made while the test runs, as a driver read from a file would have.
    fn owned(text: &str) -> Cow<'static, str> {
        Cow::Owned(text.to_owned())
    }

    /// One action and its slots, made while the test runs.
    fn offers(name: &str, action: Pattern, slots: &[Slot]) -> Cow<'static, [Action]> {
        Cow::Owned(vec![(owned(name), action, Cow::Owned(slots.to_vec()))])
    }

    #[test]
    fn a_standard_block_uses_an_action_its_driver_offers_and_names_the_part() {
        let block = |id: &str, drawer, text: &str, action: &str| StandardBlock {
            id: owned(id),
            drawer,
            text: owned(text),
            action: owned(action),
        };
        let level = block("level", Drawer::Sensors, "{part} level {socket}", "level");
        let analog = |standard: Vec<StandardBlock>| {
            check(&[&Driver {
                standard: Cow::Owned(standard),
                ..analog::DRIVER
            }])
        };
        assert_eq!(analog(vec![level.clone()]), Ok(()));
        let said = |error: &str| Err(format!("analog standard level: {error}"));
        for (wrong, error) in [
            (
                block(
                    "level",
                    Drawer::Sensors,
                    "{part} level {socket}",
                    "brightness",
                ),
                said("there is no brightness action"),
            ),
            (
                block("level", Drawer::Operators, "{part} level {socket}", "level"),
                said("the math drawer doesn't hold modules"),
            ),
            (
                block("level", Drawer::Sensors, "level {socket}", "level"),
                said("its words don't say where the part's name goes with {part}"),
            ),
            (
                block("level", Drawer::Sensors, "{part} level", "level"),
                said("the text needs the slot {socket}"),
            ),
            (
                block("Level", Drawer::Sensors, "{part} level {socket}", "level"),
                Err(
                    "analog standard Level: \"Level\" must use only small letters, digits and _"
                        .into(),
                ),
            ),
        ] {
            assert_eq!(analog(vec![wrong]), error);
        }
        assert_eq!(
            analog(vec![level.clone(), level]),
            Err("analog offers standard level twice".into())
        );
    }

    #[test]
    fn the_docs_name_every_driver_and_every_action_it_offers() {
        const DOCS: &str = include_str!("../../../docs/architecture.md");
        assert_eq!(missing_from_docs(DOCS, &DRIVERS), Vec::<String>::new());
        let without_morse = DOCS.replace("`set`, `morse`, `is_on`", "`set`, `is_on`");
        assert_eq!(
            missing_from_docs(&without_morse, &DRIVERS),
            ["digital_out morse"]
        );
        let servo_row = DOCS
            .lines()
            .find(|line| line.starts_with("| `servo` |"))
            .unwrap();
        let without_servo = DOCS.replace(&format!("{servo_row}\n"), "");
        assert_eq!(missing_from_docs(&without_servo, &DRIVERS), ["servo"]);
        let built = DOCS.replace("| Not built yet. I2C", "| I2C");
        assert_eq!(
            missing_from_docs(&built, &DRIVERS),
            ["i2c_value has no driver and doesn't say it is not built yet"]
        );
    }

    #[test]
    fn every_driver_has_its_own_type_and_offers_each_action_once() {
        assert_eq!(check(&DRIVERS), Ok(()));
        let twice = [&digital_out::DRIVER, &digital_out::DRIVER];
        assert_eq!(check(&twice), Err("two drivers are for digital_out".into()));
        let sorted = Drivers::sort(&twice);
        assert_eq!(sorted.good.len(), 1);
        assert_eq!(
            sorted.refused,
            [(
                "digital_out".to_owned(),
                "another driver is for digital_out".to_owned()
            )]
        );
        assert_eq!(Drivers::sort(&DRIVERS).good.len(), DRIVERS.len());
        let set = offers("set", SET, &[Slot::Socket, digital_out::ON_OFF]);
        let doubled = Driver {
            actions: Cow::Owned([set.as_ref(), set.as_ref()].concat()),
            ..digital_out::DRIVER
        };
        assert_eq!(
            check(&[&doubled]),
            Err("digital_out offers set twice".into())
        );
    }

    /// Checks a pretend distance sensor that offers only this action, with these slots.
    fn with_only(action: Pattern, slots: &[Slot]) -> Result<(), String> {
        check(&[&Driver {
            actions: offers("try", action, slots),
            ..pulse_echo::DRIVER
        }])
    }

    #[test]
    fn a_value_block_must_give_a_reading_the_driver_has_and_may_have_a_slot_for_its_unit() {
        use zonk_engine::{Give, Places, Type};

        let give = Give {
            field: 0,
            gives: Type::Number,
            places: Places::Exact,
        };
        assert_eq!(with_only(Pattern::Give(give), &[Slot::Socket]), Ok(()));
        let second = Give { field: 1, ..give };
        assert_eq!(
            with_only(Pattern::Give(second), &[Slot::Socket]),
            Err("pulse_echo try: reading 1 isn't a number".into())
        );
        let truth = Give {
            gives: Type::Boolean,
            ..give
        };
        assert_eq!(
            with_only(Pattern::Give(truth), &[Slot::Socket]),
            Err("pulse_echo try: reading 0 isn't a boolean".into())
        );
        // The reading is a number, so its block may give it in a unit picked in a slot.
        let slots = [Slot::Socket, units(TWO)];
        assert_eq!(with_only(Pattern::Give(give), &slots), Ok(()));
    }

    /// A slot that picks among these units.
    fn units(units: &[Unit]) -> Slot {
        Slot::Units(Units {
            name: owned("speed"),
            field: owned("SPEED"),
            units: Cow::Owned(units.to_vec()),
        })
    }

    const HALF: Change = Change {
        times: 1.0,
        over: 2.0,
        plus: 0.0,
    };
    const TWO: &[Unit] = &[
        Unit {
            id: Cow::Borrowed("whole"),
            shown: Cow::Borrowed("wholes"),
            change: None,
        },
        Unit {
            id: Cow::Borrowed("half"),
            shown: Cow::Borrowed("halves"),
            change: Some(HALF),
        },
    ];

    #[test]
    fn a_slot_for_a_unit_is_on_a_block_with_a_number_reading_and_its_units_can_be_changed_back() {
        use zonk_engine::{Compare, Give, Places, Watch, When};

        let give = Pattern::Give(Give {
            field: 0,
            gives: Type::Number,
            places: Places::Exact,
        });
        let wrong = |slots: &[Slot]| with_only(give.clone(), slots).unwrap_err();
        let with = |slot: Slot| wrong(&[Slot::Socket, slot]);
        let of = |unit: Unit| [TWO[0].clone(), unit];
        assert_eq!(
            wrong(&[Slot::Socket, units(TWO), units(TWO)]),
            "pulse_echo try: it has more than one slot for a unit"
        );
        let named = |name: &str, field: &str| {
            Slot::Units(Units {
                name: owned(name),
                field: owned(field),
                units: Cow::Owned(TWO.to_vec()),
            })
        };
        assert_eq!(
            with(named("Speed", "SPEED")),
            "pulse_echo try: the slot \"Speed\" isn't named with small letters and _"
        );
        assert_eq!(
            with(named("speed", "Speed")),
            "pulse_echo try: the slot speed's field isn't in capitals"
        );
        for (name, field) in [("limit", "SPEED"), ("speed", "LIMIT")] {
            assert_eq!(
                with(named(name, field)),
                format!("pulse_echo try: the slot {name} is named like a slot the engine has")
            );
        }
        assert_eq!(
            with(units(&[])),
            "pulse_echo try: the slot speed has no units"
        );
        for unit in [
            Unit {
                id: owned(""),
                ..TWO[1].clone()
            },
            Unit {
                shown: owned(""),
                ..TWO[1].clone()
            },
        ] {
            assert_eq!(
                with(units(&of(unit))),
                "pulse_echo try: a unit of the slot speed has no name"
            );
        }
        assert_eq!(
            with(units(&of(TWO[0].clone()))),
            "pulse_echo try: the slot speed has whole twice"
        );
        for change in [
            Change { times: 0.0, ..HALF },
            Change { over: 0.0, ..HALF },
            Change {
                plus: f64::NAN,
                ..HALF
            },
            Change {
                times: f64::INFINITY,
                ..HALF
            },
        ] {
            let unit = Unit {
                change: Some(change),
                ..TWO[1].clone()
            };
            assert_eq!(
                with(units(&of(unit))),
                "pulse_echo try: the unit half can't be changed back"
            );
        }

        // A block that waits for a number to pass a limit may have one, for the limit's unit.
        let closer = Pattern::When(When {
            field: 0,
            watch: Watch::Passes {
                compare: Some(Compare::Below),
                start: 20,
            },
        });
        let slots = [Slot::Socket, Slot::Limit, units(TWO)];
        assert_eq!(with_only(closer, &slots), Ok(()));
        // No other block may: one that waits for a boolean, gives one, or sends a command.
        let only = "only a block that gives a number reading, or waits for one to pass a limit, \
                    has a speed slot";
        let slots = [Slot::Socket, units(TWO)];
        let pressed = Pattern::When(When {
            field: 0,
            watch: Watch::TurnsTrue,
        });
        let truth = Pattern::Give(Give {
            field: 0,
            gives: Type::Boolean,
            places: Places::Exact,
        });
        for action in [pressed, truth] {
            let switch = Driver {
                actions: offers("try", action, &slots),
                ..digital_in::DRIVER
            };
            assert_eq!(check(&[&switch]), Err(format!("digital_in try: {only}")));
        }
        let light = Driver {
            actions: offers("try", SET, &slots),
            ..digital_out::DRIVER
        };
        assert_eq!(check(&[&light]), Err(format!("digital_out try: {only}")));
    }

    #[test]
    fn a_remembered_value_must_be_sent_by_a_command_that_takes_one_of_its_type() {
        use zonk_engine::Remembered;

        let remembered = Remembered {
            sent_by: owned("spin"),
            gives: Type::Number,
            places: Places::Tenths,
            not_yet: "Spin it first.".into(),
        };
        let servo = |remembered| Driver {
            actions: offers("where", Pattern::Remembered(remembered), &[Slot::Socket]),
            ..servo::DRIVER
        };
        assert_eq!(
            check(&[&servo(remembered.clone())]),
            Err("servo where: there is no spin command".into())
        );
        for sent_by in ["relax", "turn"] {
            let wrong = Remembered {
                sent_by: owned(sent_by),
                gives: if sent_by == "turn" {
                    Type::String
                } else {
                    Type::Number
                },
                ..remembered.clone()
            };
            let gives = wrong.gives;
            assert_eq!(
                check(&[&servo(wrong)]),
                Err(format!("servo where: {sent_by} doesn't take one {gives}"))
            );
        }
        let turned = Remembered {
            sent_by: owned("turn"),
            ..remembered
        };
        assert_eq!(check(&[&servo(turned)]), Ok(()));
    }

    #[test]
    fn a_step_block_fills_its_command_s_values_with_slots_of_their_types() {
        const DEGREES: Slot = number_input("degrees", "DEGREES", 90.0);
        let light = |action, slots: &[Slot]| Driver {
            actions: offers("try", action, slots),
            ..digital_out::DRIVER
        };
        assert_eq!(
            check(&[&light(SET, &[Slot::Socket, digital_out::ON_OFF])]),
            Ok(())
        );
        let blink = Pattern::Do(zonk_engine::Do {
            command: owned("blink"),
        });
        assert_eq!(
            check(&[&light(blink, &[Slot::Socket])]),
            Err("digital_out try: there is no blink command".into())
        );
        assert_eq!(
            check(&[&light(SET, &[Slot::Socket])]),
            Err("digital_out try: its slots give 0 values and set takes 1".into())
        );
        assert_eq!(
            check(&[&light(SET, &[Slot::Socket, Slot::Code])]),
            Err("digital_out try: its code slot doesn't give the boolean that set takes".into())
        );
        assert_eq!(
            check(&[&light(SET, &[Slot::Socket, DEGREES])]),
            Err("digital_out try: its degrees slot doesn't give the boolean that set takes".into())
        );
        assert_eq!(
            check(&[&light(SET, &[Slot::Socket, Slot::Seconds])]),
            Err("digital_out try: only a block that lasts for a while has a seconds slot".into())
        );
    }

    #[test]
    fn a_block_s_inputs_have_names_of_their_own_and_lists_have_choices_of_one_type() {
        use zonk_engine::{Choice, Value};

        let light = |action, slots: Vec<Slot>| {
            check(&[&Driver {
                actions: offers("try", action, &slots),
                ..digital_out::DRIVER
            }])
        };
        let list = |name: &str, field: &str, choices: Vec<Choice>| {
            Slot::Input(Input {
                name: owned(name),
                field: owned(field),
                kind: InputKind::Choice(Cow::Owned(choices)),
            })
        };
        let choice = |id: &str, value: Value| Choice {
            shown: owned(id),
            id: owned(id),
            value,
        };
        let lit = |id| choice(id, Value::Boolean(true));
        let said = |error: &str| Err(format!("digital_out try: {error}"));
        assert_eq!(
            light(
                SET,
                vec![Slot::Socket, list("glow", "GLOW", vec![lit("yes")])]
            ),
            Ok(()),
            "a list of the driver's own choices"
        );
        let wrong = [
            (
                list("Glow", "GLOW", vec![lit("yes")]),
                "the input \"Glow\" isn't named with small letters and _",
            ),
            (
                list("glow", "Glow", vec![lit("yes")]),
                "the input glow's field isn't in capitals",
            ),
            (
                list("glow", "SOCKET", vec![lit("yes")]),
                "the input glow is named like a slot the engine has",
            ),
            (
                list("limit", "LIMIT", vec![lit("yes")]),
                "the input limit is named like a slot the engine has",
            ),
            (list("glow", "GLOW", vec![]), "the list glow has no choices"),
            (
                list(
                    "glow",
                    "GLOW",
                    vec![lit("yes"), choice("no", Value::Number(0.0))],
                ),
                "the list glow has choices of more than one type",
            ),
            (
                list("glow", "GLOW", vec![lit("yes"), lit("yes")]),
                "the list glow has yes twice",
            ),
        ];
        for (input, error) in wrong {
            assert_eq!(light(SET, vec![Slot::Socket, input]), said(error));
        }
        let glow = list("glow", "GLOW", vec![lit("yes")]);
        assert_eq!(
            light(SET, vec![Slot::Socket, glow.clone(), glow.clone()]),
            said("the input glow is there twice")
        );
        let on = Pattern::Give(zonk_engine::Give {
            field: 0,
            gives: Type::Boolean,
            places: Places::Exact,
        });
        assert_eq!(
            light(on, vec![Slot::Socket, glow]),
            said("only a block that sends a command has inputs")
        );
        let turn = Pattern::Do(zonk_engine::Do {
            command: owned("turn"),
        });
        let servo = |start| {
            let slots = [Slot::Socket, number_input("degrees", "DEGREES", start)];
            check(&[&Driver {
                actions: offers("try", turn.clone(), &slots),
                ..servo::DRIVER
            }])
        };
        assert_eq!(servo(180.0), Ok(()));
        let past = servo(181.0).unwrap_err();
        assert!(past.contains("its degrees input starts outside"), "{past}");
    }

    #[test]
    fn a_timed_block_sends_a_command_its_driver_can_undo_and_has_the_slots_it_needs() {
        use zonk_engine::{ForATime, Morse, Tune, Value};

        let buzzer = |action, slots: &[Slot]| Driver {
            actions: offers("try", action, slots),
            ..tone::DRIVER
        };
        let note = || {
            Pattern::ForATime(ForATime {
                command: owned("tone"),
            })
        };
        let tune = || {
            Pattern::Tune(Tune {
                command: owned("tone"),
            })
        };
        let morse = |values: &[Value]| {
            Pattern::Morse(Morse {
                command: owned("tone"),
                values: Cow::Owned(values.to_vec()),
            })
        };
        let wrong = |action, slots: &[Slot]| check(&[&buzzer(action, slots)]);
        for (action, slots, says) in [
            (note(), &[Slot::Socket, Slot::Note, Slot::Seconds][..], None),
            (
                note(),
                &[Slot::Socket, Slot::Note],
                Some("it lasts for a seconds slot it hasn't"),
            ),
            (
                note(),
                &[Slot::Socket, Slot::Seconds],
                Some("its slots give 0 values and tone takes 1"),
            ),
            (
                Pattern::ForATime(ForATime {
                    command: owned("buzz"),
                }),
                &[Slot::Socket, Slot::Seconds],
                Some("there is no buzz command"),
            ),
            (tune(), &[Slot::Socket, Slot::Tune], None),
            (
                tune(),
                &[Slot::Socket],
                Some("it plays a tune slot it hasn't"),
            ),
            (
                Pattern::Tune(Tune {
                    command: owned("quiet"),
                }),
                &[Slot::Socket, Slot::Tune],
                Some("quiet doesn't take one pitch"),
            ),
            (
                morse(&[Value::Number(600.0)]),
                &[Slot::Socket, Slot::Code],
                None,
            ),
            (
                morse(&[Value::Number(600.0)]),
                &[Slot::Socket],
                Some("it sends a code slot it hasn't"),
            ),
            (
                morse(&[Value::Boolean(true)]),
                &[Slot::Socket, Slot::Code],
                Some("tone doesn't take [Boolean(true)]"),
            ),
        ] {
            let said = says.map(|says| format!("tone try: {says}"));
            let tried = format!("{action:?}");
            assert_eq!(wrong(action, slots), said.map_or(Ok(()), Err), "{tried}");
        }
        let endless = Driver {
            commands: Cow::Owned(vec![Command {
                undo: None,
                ..tone::DRIVER.commands[0].clone()
            }]),
            actions: offers("try", tune(), &[Slot::Socket, Slot::Tune]),
            ..tone::DRIVER
        };
        assert_eq!(
            check(&[&endless]),
            Err("tone try: nothing undoes tone".into())
        );
    }

    #[test]
    fn a_command_is_undone_by_one_the_driver_has_and_its_range_says_where_it_went() {
        use zonk_engine::{Undo, Value};

        let with = |commands: &[Command]| Driver {
            commands: Cow::Owned(commands.to_vec()),
            actions: Cow::Owned(Vec::new()),
            ..digital_out::DRIVER
        };
        let set = digital_out::DRIVER.commands[0].clone();
        assert_eq!(
            check(&[&with(&[set.clone(), set.clone()])]),
            Err("digital_out has two set commands".into())
        );
        let undone = |command: &str, values: &[Value]| Command {
            undo: Some(Undo {
                command: owned(command),
                values: Cow::Owned(values.to_vec()),
            }),
            ..set.clone()
        };
        assert_eq!(
            check(&[&with(&[undone("off", &[])])]),
            Err("digital_out set: there is no off command to undo it".into())
        );
        for (values, says) in [
            (&[][..], ""),
            (&[Value::Number(0.0)][..], "0"),
            (
                &[Value::Boolean(false), Value::Boolean(false)][..],
                "false, false",
            ),
        ] {
            assert_eq!(
                check(&[&with(&[undone("set", values)])]),
                Err(format!(
                    "digital_out set: set doesn't take [{says}] to undo it"
                ))
            );
        }
        let nothing = Command {
            undo: None,
            ..set.clone()
        };
        assert_eq!(check(&[&with(&[nothing])]), Ok(()));

        let degrees = servo::DRIVER.commands[0].clone();
        let range = degrees.takes[0].range.clone().unwrap();
        let turn = |param: Param| Command {
            takes: Cow::Owned(vec![param]),
            ..degrees.clone()
        };
        let backwards = Param {
            range: Some(Range {
                least: 180.0,
                most: 0.0,
                ..range.clone()
            }),
            ..degrees.takes[0].clone()
        };
        let named = Param {
            kind: Type::String,
            ..degrees.takes[0].clone()
        };
        for (param, wrong) in [
            (backwards.clone(), backwards.range),
            (named.clone(), named.range),
        ] {
            assert_eq!(
                check(&[&Driver {
                    commands: Cow::Owned(vec![turn(param), servo::DRIVER.commands[1].clone()]),
                    actions: Cow::Owned(Vec::new()),
                    ..servo::DRIVER
                }]),
                Err(format!(
                    "servo turn: {:?} isn't a range of numbers",
                    wrong.unwrap()
                ))
            );
        }
        let vague = Param {
            range: Some(Range {
                past: Past::Says(owned("It went somewhere.")),
                ..range
            }),
            ..degrees.takes[0].clone()
        };
        assert_eq!(
            check(&[&Driver {
                commands: Cow::Owned(vec![turn(vague), servo::DRIVER.commands[1].clone()]),
                actions: Cow::Owned(Vec::new()),
                ..servo::DRIVER
            }]),
            Err("servo turn: \"It went somewhere.\" doesn't say where it went instead".into())
        );
    }

    #[test]
    fn a_command_s_range_has_ends_that_are_numbers_in_order() {
        let degrees = servo::DRIVER.commands[0].clone();
        let range = degrees.takes[0].range.clone().unwrap();
        let ranged = |least, most| {
            let param = Param {
                range: Some(Range {
                    least,
                    most,
                    ..range.clone()
                }),
                ..degrees.takes[0].clone()
            };
            let turn = Command {
                takes: Cow::Owned(vec![param]),
                ..degrees.clone()
            };
            check(&[&Driver {
                commands: Cow::Owned(vec![turn, servo::DRIVER.commands[1].clone()]),
                actions: Cow::Owned(Vec::new()),
                ..servo::DRIVER
            }])
        };
        for (least, most) in [(f64::NAN, 180.0), (0.0, f64::NAN), (f64::NAN, f64::NAN)] {
            let wrong = Range {
                least,
                most,
                ..range.clone()
            };
            assert_eq!(
                ranged(least, most),
                Err(format!("servo turn: {wrong:?} isn't a range of numbers"))
            );
        }
        assert_eq!(ranged(90.0, 90.0), Ok(()));
        assert_eq!(ranged(0.0, 180.0), Ok(()));
    }

    #[test]
    fn an_event_watches_a_reading_of_its_type_with_the_slots_it_needs() {
        use zonk_engine::{Compare, Field, Watch, When};

        let pressed = When {
            field: 0,
            watch: Watch::TurnsTrue,
        };
        assert_eq!(
            with_only(Pattern::When(pressed), &[Slot::Socket]),
            Err("pulse_echo try: reading 0 isn't a boolean".into())
        );
        let switch = |action| Driver {
            actions: offers("when", action, &[Slot::Socket]),
            ..digital_in::DRIVER
        };
        assert_eq!(check(&[&switch(Pattern::When(pressed))]), Ok(()));
        let second = When {
            field: 1,
            ..pressed
        };
        assert_eq!(
            check(&[&switch(Pattern::When(second))]),
            Err("digital_in when: reading 1 isn't a boolean".into())
        );

        let closer = When {
            field: 0,
            watch: Watch::Passes {
                compare: Some(Compare::Below),
                start: 20,
            },
        };
        assert_eq!(
            check(&[&switch(Pattern::When(closer))]),
            Err("digital_in when: reading 0 isn't a number with a range".into())
        );
        assert_eq!(
            with_only(Pattern::When(closer), &[Slot::Socket]),
            Err("pulse_echo try: it waits to pass a limit slot it hasn't".into())
        );
        assert_eq!(
            with_only(Pattern::When(closer), &[Slot::Socket, Slot::Limit]),
            Ok(())
        );
        let chosen = When {
            watch: Watch::Passes {
                compare: None,
                start: 20,
            },
            ..closer
        };
        assert_eq!(
            with_only(Pattern::When(chosen), &[Slot::Socket, Slot::Limit]),
            Err("pulse_echo try: it chooses above or below with a compare slot it hasn't".into())
        );
        assert_eq!(
            with_only(
                Pattern::When(chosen),
                &[Slot::Socket, Slot::Limit, Slot::Compare]
            ),
            Ok(())
        );
        for slot in [Slot::Limit, Slot::Compare] {
            let extra = Driver {
                actions: offers(
                    "when",
                    Pattern::When(pressed),
                    &[Slot::Socket, slot.clone()],
                ),
                ..digital_in::DRIVER
            };
            assert_eq!(
                check(&[&extra]),
                Err(format!(
                    "digital_in when: only a block that waits to pass a limit has a {} slot",
                    slot.name()
                ))
            );
        }
        let far = When {
            watch: Watch::Passes {
                compare: Some(Compare::Below),
                start: 400,
            },
            ..closer
        };
        assert_eq!(
            with_only(Pattern::When(far), &[Slot::Socket, Slot::Limit]),
            Err(
                "pulse_echo try: its limit starts outside Span { least: 0, most: 350, rearm: 2 }"
                    .into()
            )
        );

        let unranged = vec![Field {
            range: None,
            ..pulse_echo::DRIVER.readings[0].clone()
        }];
        let ranger = Driver {
            readings: Cow::Owned(unranged),
            actions: offers("when", Pattern::When(closer), &[Slot::Socket, Slot::Limit]),
            ..pulse_echo::DRIVER
        };
        assert_eq!(
            check(&[&ranger]),
            Err("pulse_echo when: reading 0 isn't a number with a range".into())
        );
    }

    #[test]
    fn a_driver_made_while_zonk_runs_says_its_own_words_before_anything_is_sent() {
        use zonk_engine::{BlockError, Remembered};

        let part = String::from("pump");
        let says = format!("I don't know how far the {part} is open yet. Turn it first, then ask.");
        let remembered = Remembered {
            sent_by: owned("turn"),
            gives: Type::Number,
            places: Places::Tenths,
            not_yet: Cow::Owned(says.clone()),
        };
        let pump = Driver {
            actions: offers(
                "open",
                Pattern::Remembered(remembered.clone()),
                &[Slot::Socket],
            ),
            ..servo::DRIVER
        };
        assert_eq!(check(&[&pump]), Ok(()));
        let error = ZonkError::from(BlockError::NotSentYet {
            sent_by: remembered.sent_by,
            says: remembered.not_yet,
        });
        // Every part shares the code, and each has its own words.
        assert_eq!(error.code(), "not_sent_yet");
        assert_eq!(error.message(), says);
    }

    #[test]
    fn what_a_driver_s_blocks_say_before_anything_is_sent_is_short_and_plain() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        assert_eq!(errors.len(), 1, "the servo's angle");
        assert_eq!(errors[0].code(), "not_sent_yet");
        assert_eq!(
            errors[0].message(),
            "I don't know which way the servo points yet. Turn it to an angle first, then ask."
        );
        zonk_errors::testing::check_every(&errors, &zonk_engine::CHOSEN_NAMES);
    }

    #[test]
    fn a_signal_s_type_picks_its_driver_and_a_wrong_one_says_what_there_is() {
        let read = |text: &str| {
            read_signal(
                &Drivers::sort(&DRIVERS),
                "lamp",
                toml::from_str(text).unwrap(),
            )
        };
        let (driver, signal) = read("type = \"digital_out\"\npin = 2").unwrap();
        assert_eq!(
            (driver.kind.as_ref(), signal.wire()),
            ("digital_out", Wire::Second)
        );
        let fault = |text: &str| match read(text) {
            Err(Fault::NotToml(said)) => said,
            other => panic!("{other:?}"),
        };
        assert_eq!(fault("pin = 1"), "signal lamp: missing field `type`");
        assert_eq!(
            fault("type = 3\npin = 1"),
            "signal lamp: invalid type: integer, expected a string for `type`"
        );
        assert_eq!(
            fault("type = \"laser\"\npin = 1"),
            "signal lamp: unknown variant `laser`, expected one of `digital_out`, `digital_in`, \
             `tone`, `pulse_echo`, `analog`, `dht`, `text_screen`, `servo`, `led_strip`, `pwm_out`"
        );
        assert!(
            fault("type = \"digital_out\"").contains("missing field `pin`"),
            "{}",
            fault("type = \"digital_out\"")
        );
        assert!(
            fault("type = \"digital_out\"\npin = 1\nleds = 3").contains("unknown field `leds`")
        );
        assert_eq!(
            fault("type = \"digital_out\"\npin = \"one\""),
            "signal lamp: pin: invalid type: string \"one\", expected u8"
        );
        assert_eq!(
            read("type = \"digital_out\"\npin = 3").unwrap_err(),
            Fault::BadPin {
                signal: "lamp".into(),
                pin: 3
            }
        );
    }

    #[test]
    fn a_part_that_needs_the_pis_timing_takes_only_pin_1() {
        let drivers = Drivers::sort(&DRIVERS);
        let read = |text: &str| read_signal(&drivers, "lamp", toml::from_str(text).unwrap());
        for kind in ["servo", "pwm_out", "led_strip"] {
            let leds = if kind == "led_strip" {
                "\nleds = 3"
            } else {
                ""
            };
            let with = |pin: u8| read(&format!("type = \"{kind}\"\npin = {pin}{leds}"));
            let (_, first) = with(1).unwrap();
            assert_eq!(first.wire(), Wire::First, "{kind}");
            assert_eq!(
                with(2).unwrap_err(),
                Fault::OnlyFirstPin {
                    signal: "lamp".into()
                },
                "{kind}"
            );
            assert_eq!(
                with(3).unwrap_err(),
                Fault::BadPin {
                    signal: "lamp".into(),
                    pin: 3
                },
                "{kind}"
            );
        }
        let (_, light) = read("type = \"digital_out\"\npin = 2").unwrap();
        assert_eq!(light.wire(), Wire::Second, "other parts take either pin");
    }

    /// A part that does these commands, and no others.
    struct Does(&'static [&'static str]);
    impl Part for Does {
        fn socket(&self) -> &str {
            "D5"
        }
        fn act(&mut self, act: Act) -> Result<(), ZonkError> {
            if self.0.contains(&act.command.as_ref()) {
                Ok(())
            } else {
                Err(wrong_part(self.socket()))
            }
        }
    }

    #[test]
    fn a_part_must_do_every_command_its_driver_declares_and_each_one_s_undo() {
        // A light declares `set`, undone by `set`.
        let light = driver("digital_out").unwrap();
        assert_eq!(check_part(light, &mut Does(&["set"])), Ok(()));
        assert_eq!(
            check_part(light, &mut Does(&["sett"])).unwrap_err(),
            "`digital_out` declares the command `set`, but its part doesn't do it"
        );
        // A servo's `turn` is undone by another command, `relax`.
        let servo = driver("servo").unwrap();
        assert_eq!(check_part(servo, &mut Does(&["turn", "relax"])), Ok(()));
        assert_eq!(
            check_part(servo, &mut Does(&["turn"])).unwrap_err(),
            "`servo` declares that `turn` is undone by `relax`, but its part doesn't do it"
        );
        // A part that fails another way, as a board does, is not one that can't do it.
        struct Broken;
        impl Part for Broken {
            fn socket(&self) -> &str {
                "D5"
            }
            fn act(&mut self, _act: Act) -> Result<(), ZonkError> {
                Err(HardwareError::SocketBusy {
                    socket: "D5".into(),
                }
                .into())
            }
        }
        assert_eq!(check_part(light, &mut Broken), Ok(()));
    }

    #[test]
    fn a_value_sent_to_check_a_command_is_inside_what_it_takes() {
        let number = |range, places| Param {
            kind: Type::Number,
            range,
            places,
        };
        let range = |least, most| {
            Some(Range {
                least,
                most,
                past: Past::Quietly,
            })
        };
        assert_eq!(inside(&number(None, Places::Exact)), Value::number(1.0));
        assert_eq!(
            inside(&number(range(0.0, 180.0), Places::Whole)),
            Value::number(90.0)
        );
        assert_eq!(
            inside(&number(range(0.0, 255.0), Places::Whole)),
            Value::number(128.0)
        );
        // Rounding never takes it past an end.
        assert_eq!(
            inside(&number(range(0.6, 0.9), Places::Whole)),
            Value::number(0.9)
        );
        assert_eq!(
            inside(&number(range(0.0, 0.5), Places::Tenths)),
            Value::number(0.3)
        );
        let of = |kind| Param {
            kind,
            range: None,
            places: Places::Exact,
        };
        assert_eq!(inside(&of(Type::String)), Value::String("a".into()));
        assert_eq!(inside(&of(Type::Boolean)), Value::Boolean(true));
        let item = zonk_engine::Item::Number;
        assert_eq!(
            inside(&of(Type::List(item))),
            Value::List(zonk_engine::List::empty(item))
        );
    }

    #[test]
    fn a_part_that_reads_nothing_says_so_and_needs_nothing_to_be_safe() {
        struct Quiet;
        impl Part for Quiet {
            fn socket(&self) -> &str {
                "D5"
            }
            fn act(&mut self, _act: Act) -> Result<(), ZonkError> {
                Ok(())
            }
        }
        let mut quiet = Quiet;
        quiet.act(testing::numbers("quiet", &[])).unwrap();
        assert_eq!(quiet.read(), Err(wrong_part("D5")));
        assert!(!quiet.is_sensor());
        assert_eq!(quiet.make_safe(), Ok(()));
    }
}
