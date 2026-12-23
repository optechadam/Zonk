//! The blocks that module files describe, and what each kind of block does. This is the contract
//! between the module files, the compiler and the editor's drawers.

use std::collections::BTreeMap;

use crate::value::Type;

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
    /// Says whether something is on or pressed.
    IsOn,
    /// Starts a stack when something turns on.
    TurnedOn,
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
    /// Measures distance.
    Distance,
    /// Starts a stack when something comes closer.
    CloserThan,
    /// Gives a level from 0 to 100.
    Level,
    /// Gives the temperature.
    Temperature,
    /// Gives the humidity.
    Humidity,
    /// Starts a stack when a level goes above or below a number, as the block's choice says.
    Passes,
    /// Shows text on a screen's line.
    Show,
    /// Clears a screen.
    ClearScreen,
    /// Sets a screen's backlight color.
    ScreenColor,
    /// Turns a servo to an angle.
    TurnServo,
    /// Gives the angle a servo was last told.
    ServoAngle,
    /// Sets one LED of a strip or ring to a color.
    SetLed,
    /// Sets every LED of a strip or ring to a color.
    SetAllLeds,
    /// Turns every LED of a strip or ring off.
    LedsOff,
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
    /// Every action, for checking each one.
    pub const ALL: [Self; 23] = [
        Self::Set,
        Self::FlashMorse,
        Self::IsOn,
        Self::TurnedOn,
        Self::PlayNote,
        Self::StartTone,
        Self::StopTone,
        Self::PlayTune,
        Self::PlayMorse,
        Self::Distance,
        Self::CloserThan,
        Self::Level,
        Self::Temperature,
        Self::Humidity,
        Self::Passes,
        Self::Show,
        Self::ClearScreen,
        Self::ScreenColor,
        Self::TurnServo,
        Self::ServoAngle,
        Self::SetLed,
        Self::SetAllLeds,
        Self::LedsOff,
    ];

    /// Where a block with this action goes. The compiler and the drawers both ask this.
    #[must_use]
    pub const fn shape(self) -> Shape {
        match self {
            Self::TurnedOn | Self::CloserThan | Self::Passes => Shape::Event,
            Self::IsOn => Shape::Gives(Type::Boolean),
            Self::Distance
            | Self::Level
            | Self::Temperature
            | Self::Humidity
            | Self::ServoAngle => Shape::Gives(Type::Number),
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
    /// A distance or level to pass.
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

    #[test]
    fn every_action_is_listed_once() {
        for action in Action::ALL {
            // A new action makes this match fail to compile until it is added to ALL too.
            let listed = match action {
                Action::Set
                | Action::FlashMorse
                | Action::IsOn
                | Action::TurnedOn
                | Action::PlayNote
                | Action::StartTone
                | Action::StopTone
                | Action::PlayTune
                | Action::PlayMorse
                | Action::Distance
                | Action::CloserThan
                | Action::Level
                | Action::Temperature
                | Action::Humidity
                | Action::Passes
                | Action::Show
                | Action::ClearScreen
                | Action::ScreenColor
                | Action::TurnServo
                | Action::ServoAngle
                | Action::SetLed
                | Action::SetAllLeds
                | Action::LedsOff => Action::ALL.iter().filter(|other| **other == action).count(),
            };
            assert_eq!(listed, 1, "{action:?}");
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
        assert_eq!(Action::IsOn.gives(), Some(Type::Boolean));
        assert_eq!(Action::Distance.gives(), Some(Type::Number));
        assert_eq!(Action::Passes.shape(), Shape::Event);
        assert_eq!(Action::Set.shape(), Shape::Step);
        for action in Action::ALL {
            assert_eq!(
                action.gives().is_some(),
                matches!(action.shape(), Shape::Gives(_)),
                "{action:?}"
            );
        }
    }
}
