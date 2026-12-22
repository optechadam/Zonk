//! What a project becomes before it runs: a flat list of steps.

use zonk_errors::ZonkError;

use crate::{
    BlockError,
    music::{MorseStep, TuneNote},
    value::{Type, Value},
};

/// A device's place in [`Program::devices`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(usize);

impl DeviceId {
    /// The device at this place, counting from 0.
    #[must_use]
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    /// Its place, counting from 0.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0
    }
}

impl std::fmt::Display for DeviceId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// A project that is ready to run.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    /// Every script's steps, one after another.
    pub(crate) steps: Vec<Step>,
    /// The stacks that can run.
    pub(crate) scripts: Vec<Script>,
    /// Everything plugged in that the project uses.
    pub devices: Vec<Device>,
    /// What each variable holds when the project starts.
    pub(crate) variables: Vec<Value>,
    /// Each variable's name, as the kid wrote it.
    pub(crate) variable_names: Vec<String>,
    pub(crate) tunes: Vec<Vec<TuneNote>>,
    pub(crate) morse: Vec<Vec<MorseStep>>,
    /// The functions that something uses, in the order they were first used.
    pub(crate) functions: Vec<FunctionCode>,
}

/// A function, ready to run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FunctionCode {
    /// Its name, as the kid wrote it.
    pub(crate) name: String,
    /// Each input's name, in the order they go in.
    pub(crate) inputs: Vec<String>,
    /// The type it gives back, if any.
    pub(crate) gives: Option<Type>,
    pub(crate) first_step: usize,
}

/// One part of a module, on one socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// The module's ID, such as `led_button`.
    pub module: String,
    /// The part of the module, such as `light`.
    pub signal: String,
    /// The name printed on the board.
    pub socket: String,
}

/// Something that went wrong, and the block it happened on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// What went wrong.
    pub error: ZonkError,
    /// Blockly's ID for the block, if one is to blame.
    pub block: Option<String>,
}

impl From<ZonkError> for Problem {
    fn from(error: ZonkError) -> Self {
        Self { error, block: None }
    }
}

impl From<BlockError> for Problem {
    fn from(error: BlockError) -> Self {
        ZonkError::from(error).into()
    }
}

/// One stack.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Script {
    pub(crate) event: Event,
    pub(crate) first_step: usize,
    /// The event block's ID.
    pub(crate) block: String,
}

/// What starts a script.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Event {
    Started,
    Message(usize),
    TurnedOn(DeviceId),
    CloserThan(DeviceId, f64),
    /// A level goes above this.
    Above(DeviceId, f64),
    /// A level goes below this.
    Below(DeviceId, f64),
}

/// One step, and the block it came from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Step {
    pub(crate) does: Does,
    pub(crate) block: String,
    /// The block to show before this step when going step by step. Only a block's first step has
    /// one, and the step where a loop decides what comes next.
    pub(crate) pause_at: Option<String>,
    /// Every block whose work begins with this step, from the outside in: an event block, the
    /// block in the stack, then value blocks. A breakpoint on any of them pauses here. Going step
    /// by step stops only at `pause_at`.
    pub(crate) begins: Vec<String>,
}

/// What a step does. "Takes" means it uses up the newest values that earlier steps left.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Does {
    /// Leaves a value.
    Give(Value),
    /// Leaves a variable's value.
    Variable(usize),
    /// Leaves the seconds since the start or the last reset.
    Timer,
    /// Leaves the distance, in this unit.
    Distance(DeviceId, Unit),
    /// Leaves whether something is on or pressed.
    IsOn(DeviceId),
    /// Leaves a level from 0 to 100.
    Level(DeviceId),
    /// Leaves the temperature, in this scale.
    Temperature(DeviceId, Scale),
    /// Leaves the humidity, from 0 to 100 percent.
    Humidity(DeviceId),
    /// Takes a value and shows it on a screen's line.
    Show(DeviceId, u8),
    /// Clears a screen.
    ClearScreen(DeviceId),
    /// Takes three numbers, red, green and blue, and sets a screen's backlight to them.
    ScreenColor(DeviceId),
    /// Takes an angle and turns a servo to it.
    TurnServo(DeviceId),
    /// Leaves the angle a servo was last told.
    ServoAngle(DeviceId),
    /// Takes two values and leaves the answer.
    Math(Math),
    /// Takes a value and leaves the nearest whole number.
    Round,
    /// Takes two values and leaves whether it is true.
    Compare(Comparison),
    /// Takes two values and leaves whether both are true.
    And,
    /// Takes two values and leaves whether either is true.
    Or,
    /// Takes a value and leaves the opposite.
    Not,
    /// Takes two strings and leaves them joined.
    Join,
    /// Takes a string and a number, and leaves the string that many times.
    RepeatString,
    /// Takes two strings and leaves whether the second is in the first.
    Contains,
    /// Takes a string and leaves how many letters it has.
    Length,
    /// Takes a string and leaves it with no capitals.
    Lowercase,
    /// Takes a string and leaves the number written in it.
    ToNumber,
    /// Takes a string and leaves whether it is a number.
    IsNumber,
    /// Takes a value and leaves it written as a string.
    Written,
    /// Takes a number and how many decimal places, and leaves a string.
    Format,
    /// Takes a value.
    SetVariable(usize),
    /// Takes a number to add.
    ChangeVariable(usize),
    /// Takes what to write.
    Log,
    /// Takes what to print.
    Print,
    /// Takes a question, prints it, and waits for an answer typed in the console. Leaves the
    /// answer, as a number if `number`, or else as a string.
    Ask {
        number: bool,
    },
    /// Takes a value and does nothing with it.
    Forget,
    /// Takes the function's inputs, oldest first, and goes into it.
    Call(usize),
    /// Leaves the value of an input of the function it is in.
    Input(usize),
    /// Takes a value for an input of the function it is in.
    SetInput(usize),
    /// Takes a number to add to an input of the function it is in.
    ChangeInput(usize),
    /// Ends the function it is in and goes back. With `value`, takes the value to give back.
    Return {
        value: bool,
    },
    ResetTimer,
    /// Takes beats per minute.
    SetTempo,
    /// Takes seconds.
    SetMorseDot,
    /// Takes seconds.
    Wait,
    /// Goes to another step.
    Jump(usize),
    /// Takes a value, and goes to another step if it is false.
    JumpIfFalse(usize),
    /// Ends a loop's pass: goes back, and lets other scripts have a turn.
    NextPass(usize),
    /// Goes back to look again at the next tick.
    LookAgain(usize),
    /// Takes how many times, and goes to this step if that is none.
    Repeat(usize),
    /// Counts one pass, and goes back to this step if there are more.
    RepeatAgain(usize),
    /// Leaves a loop for the step after it, and forgets the count if the loop is a repeat.
    LeaveLoop {
        to: usize,
        repeat: bool,
    },
    Broadcast {
        message: usize,
        wait: bool,
    },
    Stop(Stop),
    SetLight(DeviceId, bool),
    /// Takes seconds, and plays this tone for that long.
    PlayNote(DeviceId, f64),
    /// Takes a tone.
    StartTone(DeviceId),
    StopTone(DeviceId),
    PlayTune(DeviceId, usize),
    PlayMorse(DeviceId, usize),
    FlashMorse(DeviceId, usize),
    /// The stack is finished.
    End,
}

/// A unit of distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unit {
    Centimeters,
    Inches,
}

impl Unit {
    /// How many centimeters are in one.
    pub(crate) const fn centimeters(self) -> f64 {
        match self {
            Self::Centimeters => 1.0,
            Self::Inches => 2.54,
        }
    }
}

/// A temperature scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scale {
    Celsius,
    Fahrenheit,
}

impl Scale {
    /// The same temperature in this scale.
    pub(crate) fn degrees(self, celsius: f64) -> f64 {
        match self {
            Self::Celsius => celsius,
            Self::Fahrenheit => celsius.mul_add(1.8, 32.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Math {
    Plus,
    Minus,
    Times,
    Divide,
    Remainder,
    Random,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comparison {
    Less,
    LessOrEqual,
    Equal,
    NotEqual,
    MoreOrEqual,
    More,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    This,
    Others,
    All,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_its_place_in_the_list() {
        let third = DeviceId::new(2);
        assert_eq!(third.index(), 2);
        assert_eq!(third.to_string(), "2");
        assert!(DeviceId::new(0) < third);
    }
}
