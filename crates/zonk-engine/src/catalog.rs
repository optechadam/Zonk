//! The blocks that module files describe, and what each kind of block does. This is the contract
//! between the module files, the compiler and the editor's drawers.
//!
//! Each name and list a driver declares is a [`Cow`]. A driver that comes with Zonk is written
//! as a constant and borrows them. A driver made while Zonk runs, for a part that a file
//! describes, owns them.

use std::{borrow::Cow, collections::BTreeMap};

use crate::value::{Type, Value};

/// A block that a module file describes.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleBlock {
    /// The module's ID.
    pub module: String,
    /// The module's name, for messages.
    pub name: String,
    /// The part of the module it uses.
    pub signal: String,
    /// What it does with that part.
    pub pattern: Pattern,
    /// What that part reads, as its driver declares it.
    pub readings: Cow<'static, [Field]>,
    /// What that part can be told, as its driver declares it.
    pub commands: Cow<'static, [Command]>,
    /// The block's slots, in the order its driver lists them. The slots after the socket fill a
    /// command's values in this order.
    pub slots: Cow<'static, [Slot]>,
    /// The sockets the module can be plugged into.
    pub sockets: Vec<String>,
}

/// How a module's block works: one of the engine's few patterns, with what it needs from its
/// part's driver. A new kind of part uses these, so the engine knows no kind of part by name.
#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    /// Sends its part a command for the block's seconds, then undoes it.
    ForATime(ForATime),
    /// Plays a tune with a command that takes a pitch.
    Tune(Tune),
    /// Sends Morse code with a command for "on".
    Morse(Morse),
    /// Sends its part a command now.
    Do(Do),
    /// Gives one of its part's readings.
    Give(Give),
    /// Gives the last value this run sent its part with a command.
    Remembered(Remembered),
    /// Starts a stack when one of its part's readings turns true, or goes past a limit.
    When(When),
}

/// Where a block goes in a stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Starts a stack when something happens, or holds a function's blocks.
    Event,
    /// Goes in a slot and gives a value of this type.
    Gives(Type),
    /// Goes in a slot and gives a value of the type of what it names: a variable, a function or
    /// one of its inputs.
    GivesNamed,
    /// Goes in a stack and does something.
    Step,
}

impl Pattern {
    /// Where a block with this pattern goes. The compiler and the drawers both ask this.
    #[must_use]
    pub const fn shape(&self) -> Shape {
        match self {
            Self::When(_) => Shape::Event,
            Self::Give(give) => Shape::Gives(give.gives),
            Self::Remembered(remembered) => Shape::Gives(remembered.gives),
            Self::Do(_) | Self::ForATime(_) | Self::Tune(_) | Self::Morse(_) => Shape::Step,
        }
    }

    /// The type of value a block with this pattern gives, if it gives one.
    #[must_use]
    pub const fn gives(&self) -> Option<Type> {
        match self.shape() {
            Shape::Gives(kind) => Some(kind),
            Shape::Event | Shape::Step | Shape::GivesNamed => None,
        }
    }
}

/// One thing a part reads, such as a distance in centimeters, as its driver declares it.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Its name, such as `centimeters`.
    pub name: Cow<'static, str>,
    /// The type of its value.
    pub kind: Type,
    /// How a number is shown live, once for each unit it is shown in. A boolean is shown as on or
    /// off.
    pub shown: Cow<'static, [Shown]>,
    /// The numbers a number reading can be. `None` for a boolean or a string.
    pub range: Option<Span>,
}

/// The numbers a reading can be, such as 0 to 100 for a level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// The lowest.
    pub least: i32,
    /// The highest.
    pub most: i32,
    /// How far it must go back past a "when" block's limit before that block can start its stack
    /// again, so a reading that wobbles near the limit doesn't start it over and over.
    pub rearm: u16,
}

/// One way a reading is shown live, such as a distance in inches.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// What it is changed into first, if anything.
    pub change: Option<Change>,
    /// How closely it is shown.
    pub places: Places,
    /// The unit written after it, such as `cm`.
    pub unit: Cow<'static, str>,
    /// The word written before it, such as `level`, if any.
    pub label: Option<Cow<'static, str>>,
}

/// What a reading is changed into, such as a distance in centimeters into inches: the reading
/// times `times`, over `over`, plus `plus`. A part's driver declares it, so the engine names no
/// unit of its own.
///
/// It has a number to divide by as well as one to multiply by, so each change is written with
/// the number people know, such as 2.54 centimeters in an inch, and comes out exactly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    /// What the reading is multiplied by.
    pub times: f64,
    /// What it is divided by. Never 0.
    pub over: f64,
    /// What is added after.
    pub plus: f64,
}

impl Change {
    /// The reading, changed.
    #[must_use]
    pub fn of(self, number: f64) -> f64 {
        (number / self.over).mul_add(self.times, self.plus)
    }

    /// A number in the changed unit, changed back into the reading's own, such as a limit in
    /// inches into centimeters.
    #[must_use]
    pub fn back(self, number: f64) -> f64 {
        (number - self.plus) / self.times * self.over
    }
}

/// One unit a block can give its reading in, as its part's driver declares it.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    /// The name a saved project keeps, such as `in`. It never changes.
    pub id: Cow<'static, str>,
    /// The words shown in the block's list, such as `inches`.
    pub shown: Cow<'static, str>,
    /// What the reading is changed into. `None` for the unit the part reads in.
    pub change: Option<Change>,
}

/// A slot that picks the unit a block's reading is given in, or its limit is written in.
#[derive(Debug, Clone, PartialEq)]
pub struct Units {
    /// Its name between braces in a module file, such as `unit`.
    pub name: Cow<'static, str>,
    /// The name the editor gives its list, such as `UNIT`.
    pub field: Cow<'static, str>,
    /// The units to pick from. The first is picked in a new block.
    pub units: Cow<'static, [Unit]>,
}

/// How closely a number is given or shown, as closer than that is only noise to a kid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Places {
    /// As it is.
    Exact,
    /// The nearest whole number.
    Whole,
    /// The nearest tenth.
    Tenths,
}

impl Places {
    /// The number, rounded.
    #[must_use]
    pub fn round(self, number: f64) -> f64 {
        match self {
            Self::Exact => number,
            Self::Whole => number.round(),
            Self::Tenths => (number * 10.0).round() / 10.0,
        }
    }

    /// The value, rounded if it is a number.
    #[must_use]
    pub fn value(self, value: Value) -> Value {
        match value {
            Value::Number(number) => Value::number(self.round(number)),
            other => other,
        }
    }
}

/// A block that gives one of its part's readings. If the block has a [`Slot::Units`] slot, the
/// reading is given in the unit picked there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Give {
    /// Which reading, counted from 0 in the order its driver declares them.
    pub field: usize,
    /// Its type.
    pub gives: Type,
    /// How closely it is given.
    pub places: Places,
}

/// A block that gives the last value this run sent its part with a command, as for a part that
/// can't be read, such as a servo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remembered {
    /// The command whose last value it gives, by its name.
    pub sent_by: Cow<'static, str>,
    /// Its type.
    pub gives: Type,
    /// How closely it is given.
    pub places: Places,
    /// The mistake before anything was sent: a code for the log and a sentence for the kid.
    pub not_yet: NotYet,
}

/// Something a part can be told, as its driver declares it, such as a servo's `turn`.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// Its name, such as `turn`.
    pub name: Cow<'static, str>,
    /// The values it takes, in order.
    pub takes: Cow<'static, [Param]>,
    /// The command that undoes it, when a note ends or the part isn't used any more. `None` if
    /// there is nothing to undo.
    pub undo: Option<Undo>,
}

/// One value a command takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    /// Its type. A string takes a value of any type, written as the console would.
    pub kind: Type,
    /// For a number, the numbers it can be, if not any.
    pub range: Option<Range>,
    /// For a number, how closely it is sent.
    pub places: Places,
}

/// The numbers a command's value can be.
#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    /// The lowest.
    pub least: f64,
    /// The highest.
    pub most: f64,
    /// What happens to a number past either end. It goes to that end either way.
    pub past: Past,
}

/// What a command says when a block gives it a number past an end of its range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Past {
    /// Nothing, as for a color.
    Quietly,
    /// These words in the console, once for each block in a run, so a loop doesn't fill it.
    /// `{went}` becomes the end it went to and `{asked}` the number it was given.
    Says(Cow<'static, str>),
}

impl Past {
    /// What it says when a number past the end went to `went` instead of `asked`, if anything.
    #[must_use]
    pub fn words(&self, asked: f64, went: f64) -> Option<String> {
        let Self::Says(words) = self else {
            return None;
        };
        let (asked, went) = (Value::Number(asked), Value::Number(went));
        Some(
            words
                .replace("{went}", &went.to_string())
                .replace("{asked}", &asked.to_string()),
        )
    }
}

/// The command, and its values, that undoes another.
#[derive(Debug, Clone, PartialEq)]
pub struct Undo {
    /// Its name, such as `relax`.
    pub command: Cow<'static, str>,
    /// Its values, such as `false` for a light's `set`.
    pub values: Cow<'static, [Value]>,
}

/// A block that sends its part one command now, with the values its slots give, in order. What
/// the command does stays until the part is undone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Do {
    /// The command, by its name.
    pub command: Cow<'static, str>,
}

/// A block that sends its part one command, with the values its slots give, for as many seconds as
/// its `seconds` slot says, then undoes it, as "play note" does. The end of a sound is quiet for a
/// moment, so repeated notes sound separate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForATime {
    /// The command, by its name.
    pub command: Cow<'static, str>,
}

/// A block that plays a tune: each note is a command that takes its pitch in hertz, undone at
/// the note's end, and a rest sends nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tune {
    /// The command, by its name.
    pub command: Cow<'static, str>,
}

/// A block that sends Morse code: a command with these values for each dot or dash, and the
/// command that undoes it for each gap.
#[derive(Debug, Clone, PartialEq)]
pub struct Morse {
    /// The command, by its name.
    pub command: Cow<'static, str>,
    /// Its values, such as the pitch of a buzzer's Morse.
    pub values: Cow<'static, [Value]>,
}

/// A block that starts its stack when one of its part's readings changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct When {
    /// Which reading, counted from 0 in the order its driver declares them.
    pub field: usize,
    /// What it waits for.
    pub watch: Watch,
}

/// What a "when" block waits for its reading to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch {
    /// A boolean reading turns true, such as a button being pressed. One that is already true at
    /// the start must first be seen false, so a button held down at the start isn't a press.
    TurnsTrue,
    /// A number reading goes past the block's `limit` slot, kept inside the reading's range. One
    /// already past it at the start counts straight away, so a night light started in the dark
    /// comes on.
    Passes {
        /// Above or below. `None` if the block's `compare` slot chooses.
        compare: Option<Compare>,
        /// The limit a new block starts with.
        start: i32,
    },
}

/// Which way a reading goes past a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    /// Higher than the limit.
    Above,
    /// Lower than the limit.
    Below,
}

/// What a block says when it asks for a value that hasn't been sent yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotYet {
    /// The code in the log, such as `servo_angle_unknown`.
    pub code: &'static str,
    /// What happened and what to try, in a kid's words.
    pub says: &'static str,
}

/// A drawer of blocks in the editor, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Drawer {
    /// Blocks that start a stack.
    Events,
    /// Waits, loops and choices.
    Control,
    /// Lights, relays and other things that turn on and off.
    Lights,
    /// Buzzers.
    Sound,
    /// Things that measure.
    Sensors,
    /// Servos.
    Motion,
    /// Screens.
    Screen,
    /// Numbers, text and sums. Its color and icon are called `math`.
    Operators,
    /// True or false.
    Logic,
    /// Variables.
    Variables,
    /// Lists.
    Lists,
    /// Functions.
    Functions,
}

impl Drawer {
    /// Every drawer, in the order the editor shows them.
    pub const ALL: [Self; 12] = [
        Self::Events,
        Self::Control,
        Self::Lights,
        Self::Sound,
        Self::Sensors,
        Self::Motion,
        Self::Screen,
        Self::Operators,
        Self::Logic,
        Self::Variables,
        Self::Lists,
        Self::Functions,
    ];

    /// Its name in module files, the theme and the icon files.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Events => "events",
            Self::Control => "control",
            Self::Lights => "lights",
            Self::Sound => "sound",
            Self::Sensors => "sensors",
            Self::Motion => "motion",
            Self::Screen => "screen",
            Self::Operators => "math",
            Self::Logic => "logic",
            Self::Variables => "variables",
            Self::Lists => "lists",
            Self::Functions => "functions",
        }
    }

    /// The name people see.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Events => "Events",
            Self::Control => "Control",
            Self::Lights => "Lights",
            Self::Sound => "Sound",
            Self::Sensors => "Sensors",
            Self::Motion => "Motion",
            Self::Screen => "Screen",
            Self::Operators => "Operators",
            Self::Logic => "Logic",
            Self::Variables => "Variables",
            Self::Lists => "Lists",
            Self::Functions => "Functions",
        }
    }

    /// Whether module files may put their blocks in it.
    #[must_use]
    pub const fn holds_modules(self) -> bool {
        match self {
            Self::Events
            | Self::Lights
            | Self::Sound
            | Self::Sensors
            | Self::Motion
            | Self::Screen => true,
            Self::Control
            | Self::Operators
            | Self::Logic
            | Self::Variables
            | Self::Lists
            | Self::Functions => false,
        }
    }

    /// Whether it has a block that starts a stack.
    #[must_use]
    pub const fn has_hats(self) -> bool {
        match self {
            Self::Events | Self::Functions => true,
            Self::Control
            | Self::Lights
            | Self::Sound
            | Self::Sensors
            | Self::Motion
            | Self::Screen
            | Self::Operators
            | Self::Logic
            | Self::Variables
            | Self::Lists => false,
        }
    }

    /// The drawer with this name.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|drawer| drawer.id() == id)
    }
}

/// A slot in a module block's words, such as `{socket}`. The engine names only the slots that
/// mean something to a pattern; every other value a block sends is an input its driver declares.
#[derive(Debug, Clone, PartialEq)]
pub enum Slot {
    /// Which socket the module is in.
    Socket,
    /// Morse code.
    Code,
    /// A note, such as C4.
    Note,
    /// How long, in seconds.
    Seconds,
    /// A tune.
    Tune,
    /// A number for a reading to go past.
    Limit,
    /// Above or below.
    Compare,
    /// The unit its reading is given in, or its limit is written in, from those its driver
    /// declares.
    Units(Units),
    /// A value the block sends, as its driver declares it.
    Input(Input),
}

impl Slot {
    /// Every slot a pattern needs. Inputs and units are each driver's own.
    pub const ALL: [Self; 7] = [
        Self::Socket,
        Self::Code,
        Self::Note,
        Self::Seconds,
        Self::Tune,
        Self::Limit,
        Self::Compare,
    ];

    /// Its name between braces in a module file.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Socket => "socket",
            Self::Code => "code",
            Self::Note => "note",
            Self::Seconds => "seconds",
            Self::Tune => "tune",
            Self::Limit => "limit",
            Self::Compare => "compare",
            Self::Units(units) => &units.name,
            Self::Input(input) => &input.name,
        }
    }

    /// The pattern slot with this name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.name() == name)
    }
}

/// A value a block sends its part, declared by the part's driver. The editor draws every input
/// from this alone, so a new part's block needs no code in the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// Its name between braces in a module file, such as `degrees`.
    pub name: Cow<'static, str>,
    /// The name the editor gives its socket or list, such as `DEGREES`.
    pub field: Cow<'static, str>,
    /// What goes in it.
    pub kind: InputKind,
}

impl Input {
    /// The type of value it sends: none for a list with no choices, which the driver check turns
    /// down.
    #[must_use]
    pub fn gives(&self) -> Option<Type> {
        match &self.kind {
            InputKind::Number { .. } => Some(Type::Number),
            InputKind::Text { .. } => Some(Type::String),
            InputKind::Choice(choices) => choices.first().map(|choice| choice.value.kind()),
        }
    }
}

/// What goes in an input.
#[derive(Debug, Clone, PartialEq)]
pub enum InputKind {
    /// A socket for a number block, which starts holding this number. The command it fills says
    /// how far the number may go.
    Number {
        /// The number it starts with.
        start: f64,
    },
    /// A socket for a block of any type, sent as text. It starts holding this text.
    Text {
        /// The text it starts with.
        start: Cow<'static, str>,
    },
    /// A list to pick from. The first choice is picked to begin with.
    Choice(Cow<'static, [Choice]>),
}

/// One choice in an input's list.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// The words the list shows.
    pub shown: Cow<'static, str>,
    /// The name a saved project keeps.
    pub id: Cow<'static, str>,
    /// The value the block sends when it is picked.
    pub value: Value,
}

/// The module blocks that are available, by block type.
pub type Catalog = BTreeMap<String, ModuleBlock>;

#[cfg(test)]
mod tests {
    use super::*;

    const SET: Do = Do {
        command: Cow::Borrowed("set"),
    };

    const INCHES: Change = Change {
        times: 1.0,
        over: 2.54,
        plus: 0.0,
    };
    const FAHRENHEIT: Change = Change {
        times: 1.8,
        over: 1.0,
        plus: 32.0,
    };
    const SAME: Change = Change {
        times: 1.0,
        over: 1.0,
        plus: 0.0,
    };

    const PRESSED: When = When {
        field: 0,
        watch: Watch::TurnsTrue,
    };

    #[test]
    fn a_block_that_gives_a_reading_or_what_was_sent_gives_its_type() {
        let give = Give {
            field: 1,
            gives: Type::Number,
            places: Places::Whole,
        };
        assert_eq!(Pattern::Give(give).shape(), Shape::Gives(Type::Number));
        let on = Give {
            gives: Type::Boolean,
            ..give
        };
        assert_eq!(Pattern::Give(on).gives(), Some(Type::Boolean));
        let not_yet = NotYet {
            code: "angle_unknown",
            says: "Turn it first.",
        };
        let sent = Remembered {
            sent_by: "turn".to_owned().into(),
            gives: Type::Number,
            places: Places::Tenths,
            not_yet,
        };
        assert_eq!(Pattern::Remembered(sent).gives(), Some(Type::Number));
        assert_eq!(Pattern::Do(SET).gives(), None);
        assert_eq!(Pattern::When(PRESSED).shape(), Shape::Event);
    }

    #[test]
    fn a_reading_is_changed_and_rounded_as_asked() {
        assert_eq!(INCHES.of(25.4), 10.0);
        assert_eq!(FAHRENHEIT.of(21.5), 70.7);
        assert_eq!(SAME.of(21.5), 21.5);
        assert_eq!(Places::Exact.round(2.345), 2.345);
        assert_eq!(Places::Whole.round(62.5), 63.0);
        assert_eq!(Places::Tenths.round(118.11), 118.1);
        assert_eq!(Places::Whole.value(Value::number(2.6)), Value::number(3.0));
        assert_eq!(
            Places::Whole.value(Value::Boolean(true)),
            Value::Boolean(true)
        );
    }

    #[test]
    fn a_number_past_an_end_says_where_it_went_in_the_driver_s_words_or_nothing() {
        let says = Past::Says(
            "It goes from 0 to 9, so it went to {went} instead of {asked}."
                .to_owned()
                .into(),
        );
        assert_eq!(
            says.words(12.5, 9.0).as_deref(),
            Some("It goes from 0 to 9, so it went to 9 instead of 12.5.")
        );
        assert_eq!(Past::Quietly.words(300.0, 255.0), None);
    }

    #[test]
    fn a_limit_in_a_block_s_unit_is_changed_back_into_the_reading_s() {
        assert_eq!(INCHES.back(10.0), 25.4);
        assert_eq!(FAHRENHEIT.back(212.0), 100.0);
        assert_eq!(SAME.back(21.5), 21.5);
        for celsius in [-40.0, 0.0, 21.5, 37.0] {
            let there = FAHRENHEIT.of(celsius);
            assert!((FAHRENHEIT.back(there) - celsius).abs() < 1e-9);
        }
    }

    #[test]
    fn an_input_gives_the_type_of_what_goes_in_it_and_is_named_as_its_driver_says() {
        let input = |kind| Input {
            name: "speed".to_owned().into(),
            field: "SPEED".to_owned().into(),
            kind,
        };
        let number = input(InputKind::Number { start: 3.0 });
        assert_eq!(number.gives(), Some(Type::Number));
        assert_eq!(Slot::Input(number).name(), "speed");
        assert_eq!(
            Slot::from_name("speed"),
            None,
            "inputs are each driver's own"
        );
        assert_eq!(
            input(InputKind::Text {
                start: "hi".to_owned().into()
            })
            .gives(),
            Some(Type::String)
        );
        let fast = Choice {
            shown: "fast".to_owned().into(),
            id: "fast".to_owned().into(),
            value: Value::Boolean(true),
        };
        assert_eq!(
            input(InputKind::Choice(vec![fast].into())).gives(),
            Some(Type::Boolean)
        );
        assert_eq!(input(InputKind::Choice(Vec::new().into())).gives(), None);
    }

    #[test]
    fn drawers_and_slots_are_found_by_their_names() {
        for drawer in Drawer::ALL {
            assert_eq!(Drawer::from_id(drawer.id()), Some(drawer));
        }
        for slot in Slot::ALL {
            assert_eq!(Slot::from_name(slot.name()), Some(slot));
        }
        assert_eq!(Drawer::from_id("Operators"), None);
        assert_eq!(Drawer::from_id("math"), Some(Drawer::Operators));
        assert_eq!(Slot::from_name("onoff"), None);
        let mut ids: Vec<&str> = Drawer::ALL.map(Drawer::id).to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Drawer::ALL.len());
        let slots = Slot::ALL;
        let mut names: Vec<&str> = slots.iter().map(Slot::name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Slot::ALL.len());
    }

    #[test]
    fn modules_go_in_their_own_drawers_and_hats_start_stacks() {
        let holding: Vec<Drawer> = Drawer::ALL
            .into_iter()
            .filter(|drawer| drawer.holds_modules())
            .collect();
        assert_eq!(
            holding,
            [
                Drawer::Events,
                Drawer::Lights,
                Drawer::Sound,
                Drawer::Sensors,
                Drawer::Motion,
                Drawer::Screen
            ]
        );
        let hats: Vec<Drawer> = Drawer::ALL
            .into_iter()
            .filter(|drawer| drawer.has_hats())
            .collect();
        assert_eq!(hats, [Drawer::Events, Drawer::Functions]);
        assert_eq!(Drawer::Operators.title(), "Operators");
    }

    #[test]
    fn only_a_block_that_gives_a_value_has_a_type() {
        let passes = When {
            field: 1,
            watch: Watch::Passes {
                compare: None,
                start: 50,
            },
        };
        assert_eq!(Pattern::When(passes).shape(), Shape::Event);
        assert_eq!(Pattern::Do(SET).shape(), Shape::Step);
        for action in [
            Pattern::Do(SET),
            Pattern::When(PRESSED),
            Pattern::When(passes),
            Pattern::ForATime(ForATime {
                command: Cow::Borrowed("tone"),
            }),
            Pattern::Tune(Tune {
                command: Cow::Borrowed("tone"),
            }),
            Pattern::Morse(Morse {
                command: Cow::Borrowed("set"),
                values: vec![Value::Boolean(true)].into(),
            }),
        ] {
            assert_eq!(action.gives(), None, "{action:?}");
        }
    }
}
