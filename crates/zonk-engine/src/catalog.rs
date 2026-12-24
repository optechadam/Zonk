//! The blocks that module files describe, and what each kind of block does. This is the contract
//! between the module files, the compiler and the editor's drawers.

use std::collections::BTreeMap;

use crate::{
    program::{Scale, Unit},
    value::Type,
};

/// A block that a module file describes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleBlock {
    /// The module's ID.
    pub module: String,
    /// The module's name, for messages.
    pub name: String,
    /// The part of the module it uses.
    pub signal: String,
    /// What it does with that part.
    pub action: Action,
    /// What that part reads, as its driver declares it.
    pub readings: &'static [Field],
    /// The sockets the module can be plugged into.
    pub sockets: Vec<String>,
}

/// What a module's block can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Turns a light or relay on or off.
    Set,
    /// Flashes Morse code.
    FlashMorse,
    /// Plays a note for a time.
    PlayNote,
    /// Starts a tone.
    StartTone,
    /// Stops the sound.
    StopTone,
    /// Plays a tune.
    PlayTune,
    /// Plays Morse code.
    PlayMorse,
    /// Shows text on a screen's line.
    Show,
    /// Clears a screen.
    ClearScreen,
    /// Sets a screen's backlight color.
    ScreenColor,
    /// Turns a servo to an angle.
    TurnServo,
    /// Sets one LED of a strip or ring to a color.
    SetLed,
    /// Sets every LED of a strip or ring to a color.
    SetAllLeds,
    /// Turns every LED of a strip or ring off.
    LedsOff,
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

impl Action {
    /// Where a block with this action goes. The compiler and the drawers both ask this.
    #[must_use]
    pub const fn shape(self) -> Shape {
        match self {
            Self::When(_) => Shape::Event,
            Self::Give(give) => Shape::Gives(give.gives),
            Self::Remembered(remembered) => Shape::Gives(remembered.gives),
            Self::Set
            | Self::FlashMorse
            | Self::PlayNote
            | Self::StartTone
            | Self::StopTone
            | Self::PlayTune
            | Self::PlayMorse
            | Self::Show
            | Self::ClearScreen
            | Self::ScreenColor
            | Self::TurnServo
            | Self::SetLed
            | Self::SetAllLeds
            | Self::LedsOff => Shape::Step,
        }
    }

    /// The type of value a block with this action gives, if it gives one.
    #[must_use]
    pub const fn gives(self) -> Option<Type> {
        match self.shape() {
            Shape::Gives(kind) => Some(kind),
            Shape::Event | Shape::Step | Shape::GivesNamed => None,
        }
    }
}

/// One thing a part reads, such as a distance in centimeters, as its driver declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// Its name, such as `centimeters`.
    pub name: &'static str,
    /// The type of its value.
    pub kind: Type,
    /// How a number is shown live, once for each unit it is shown in. A boolean is shown as on or
    /// off.
    pub shown: &'static [Shown],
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// What it is changed into first, if anything.
    pub change: Option<Change>,
    /// How closely it is shown.
    pub places: Places,
    /// The unit written after it, such as `cm`.
    pub unit: &'static str,
    /// The word written before it, such as `level`, if any.
    pub label: Option<&'static str>,
}

/// What a reading is changed into: a distance in centimeters into another unit, or a temperature
/// in degrees Celsius into another scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// A distance in centimeters, in this unit.
    Length(Unit),
    /// A temperature in degrees Celsius, in this scale.
    Heat(Scale),
}

impl Change {
    /// The reading, changed.
    #[must_use]
    pub fn of(self, number: f64) -> f64 {
        match self {
            Self::Length(unit) => number / unit.centimeters(),
            Self::Heat(scale) => scale.degrees(number),
        }
    }

    /// A number in the changed unit, changed back into the reading's own, such as a limit in
    /// inches into centimeters.
    #[must_use]
    pub fn back(self, number: f64) -> f64 {
        match self {
            Self::Length(unit) => number * unit.centimeters(),
            Self::Heat(scale) => scale.celsius(number),
        }
    }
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
}

/// A block that gives one of its part's readings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Give {
    /// Which reading, counted from 0 in the order its driver declares them.
    pub field: usize,
    /// Its type.
    pub gives: Type,
    /// Which of the block's slots changes it, if any.
    pub changed_by: Option<ChangedBy>,
    /// How closely it is given.
    pub places: Places,
}

/// A slot that changes a reading before a block gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangedBy {
    /// The `unit` slot: centimeters or inches.
    Unit,
    /// The `scale` slot: degrees Celsius or Fahrenheit.
    Scale,
}

/// A block that gives the last value this run sent its part with a command, as for a part that
/// can't be read, such as a servo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Remembered {
    /// The action whose value it gives, by its name after the dot in `use`.
    pub sent_by: &'static str,
    /// Its type.
    pub gives: Type,
    /// The mistake before anything was sent: a code for the log and a sentence for the kid.
    pub not_yet: NotYet,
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
        /// Which of the block's slots the limit is in, if not the reading's own unit.
        changed_by: Option<ChangedBy>,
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
    /// Functions.
    Functions,
}

impl Drawer {
    /// Every drawer, in the order the editor shows them.
    pub const ALL: [Self; 11] = [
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
            Self::Control | Self::Operators | Self::Logic | Self::Variables | Self::Functions => {
                false
            }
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
            | Self::Variables => false,
        }
    }

    /// The drawer with this name.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|drawer| drawer.id() == id)
    }
}

/// A slot in a module block's words, such as `{socket}`. Each kind of block needs its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// Which socket the module is in.
    Socket,
    /// On or off.
    OnOff,
    /// Morse code.
    Code,
    /// A note, such as C4.
    Note,
    /// How long, in seconds.
    Seconds,
    /// A pitch in hertz.
    Hz,
    /// A tune.
    Tune,
    /// Centimeters or inches.
    Unit,
    /// A number for a reading to go past.
    Limit,
    /// Above or below.
    Compare,
    /// Celsius or Fahrenheit.
    Scale,
    /// Text to show.
    Text,
    /// A screen's line.
    Line,
    /// How much red.
    Red,
    /// How much green.
    Green,
    /// How much blue.
    Blue,
    /// A servo's angle.
    Degrees,
    /// Which LED of a strip or ring, counted from 0 as in most code.
    Led,
}

impl Slot {
    /// Every slot.
    pub const ALL: [Self; 18] = [
        Self::Socket,
        Self::OnOff,
        Self::Code,
        Self::Note,
        Self::Seconds,
        Self::Hz,
        Self::Tune,
        Self::Unit,
        Self::Limit,
        Self::Compare,
        Self::Scale,
        Self::Text,
        Self::Line,
        Self::Red,
        Self::Green,
        Self::Blue,
        Self::Degrees,
        Self::Led,
    ];

    /// Its name between braces in a module file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Socket => "socket",
            Self::OnOff => "on_off",
            Self::Code => "code",
            Self::Note => "note",
            Self::Seconds => "seconds",
            Self::Hz => "hz",
            Self::Tune => "tune",
            Self::Unit => "unit",
            Self::Limit => "limit",
            Self::Compare => "compare",
            Self::Scale => "scale",
            Self::Text => "text",
            Self::Line => "line",
            Self::Red => "red",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Degrees => "degrees",
            Self::Led => "led",
        }
    }

    /// The slot with this name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.name() == name)
    }
}

/// The module blocks that are available, by block type.
pub type Catalog = BTreeMap<String, ModuleBlock>;

#[cfg(test)]
mod tests {
    use super::*;

    const PRESSED: When = When {
        field: 0,
        watch: Watch::TurnsTrue,
    };

    #[test]
    fn a_block_that_gives_a_reading_or_what_was_sent_gives_its_type() {
        let give = Give {
            field: 1,
            gives: Type::Number,
            changed_by: None,
            places: Places::Whole,
        };
        assert_eq!(Action::Give(give).shape(), Shape::Gives(Type::Number));
        let on = Give {
            gives: Type::Boolean,
            ..give
        };
        assert_eq!(Action::Give(on).gives(), Some(Type::Boolean));
        let not_yet = NotYet {
            code: "angle_unknown",
            says: "Turn it first.",
        };
        let sent = Remembered {
            sent_by: "turn",
            gives: Type::Number,
            not_yet,
        };
        assert_eq!(Action::Remembered(sent).gives(), Some(Type::Number));
        assert_eq!(Action::Set.gives(), None);
        assert_eq!(Action::When(PRESSED).shape(), Shape::Event);
    }

    #[test]
    fn a_reading_is_changed_and_rounded_as_asked() {
        assert_eq!(Change::Length(Unit::Inches).of(25.4), 10.0);
        assert_eq!(Change::Length(Unit::Centimeters).of(25.4), 25.4);
        assert_eq!(Change::Heat(Scale::Fahrenheit).of(21.5), 70.7);
        assert_eq!(Change::Heat(Scale::Celsius).of(21.5), 21.5);
        assert_eq!(Places::Exact.round(2.345), 2.345);
        assert_eq!(Places::Whole.round(62.5), 63.0);
        assert_eq!(Places::Tenths.round(118.11), 118.1);
    }

    #[test]
    fn a_limit_in_a_block_s_unit_is_changed_back_into_the_reading_s() {
        assert_eq!(Change::Length(Unit::Inches).back(10.0), 25.4);
        assert_eq!(Change::Length(Unit::Centimeters).back(25.4), 25.4);
        assert_eq!(Change::Heat(Scale::Fahrenheit).back(212.0), 100.0);
        assert_eq!(Change::Heat(Scale::Celsius).back(21.5), 21.5);
        for celsius in [-40.0, 0.0, 21.5, 37.0] {
            let there = Change::Heat(Scale::Fahrenheit).of(celsius);
            assert!((Change::Heat(Scale::Fahrenheit).back(there) - celsius).abs() < 1e-9);
        }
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
        let mut names: Vec<&str> = Slot::ALL.map(Slot::name).to_vec();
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
                changed_by: None,
                start: 50,
            },
        };
        assert_eq!(Action::When(passes).shape(), Shape::Event);
        assert_eq!(Action::Set.shape(), Shape::Step);
        for action in [
            Action::Set,
            Action::When(PRESSED),
            Action::When(passes),
            Action::TurnServo,
            Action::LedsOff,
        ] {
            assert_eq!(action.gives(), None, "{action:?}");
        }
    }
}
