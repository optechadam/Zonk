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
}

/// Where a block goes in a stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Starts a stack when something happens.
    Event,
    /// Goes in a slot and gives a value of this type.
    Gives(Type),
    /// Goes in a stack and does something.
    Step,
}

impl Action {
    /// Every action, for checking each one.
    pub const ALL: [Self; 20] = [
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
            | Self::TurnServo => Shape::Step,
        }
    }

    /// The type of value a block with this action gives, if it gives one.
    #[must_use]
    pub const fn gives(self) -> Option<Type> {
        match self.shape() {
            Shape::Gives(kind) => Some(kind),
            Shape::Event | Shape::Step => None,
        }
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
                | Action::ServoAngle => {
                    Action::ALL.iter().filter(|other| **other == action).count()
                }
            };
            assert_eq!(listed, 1, "{action:?}");
        }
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
