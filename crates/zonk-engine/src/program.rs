//! What a project becomes before it runs: a flat list of steps.

use std::cmp::Ordering;

use zonk_errors::ZonkError;

use crate::{
    BlockError,
    catalog::{Change, Command, NotYet, Places},
    list::{Item, List},
    music::{MorseStep, TuneNote},
    random::Random,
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
    /// Each switch's cases, in the order the switches were read.
    pub(crate) switches: Vec<SwitchCode>,
}

/// Where a switch goes for each value.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SwitchCode {
    /// Each case's value, and the step its blocks start at.
    pub(crate) cases: Vec<(Value, usize)>,
    /// The step to go to when no case matches: the default's blocks, or the step after the switch.
    pub(crate) otherwise: usize,
}

impl SwitchCode {
    /// The step to go to for this value.
    pub(crate) fn step_for(&self, value: &Value) -> usize {
        self.cases
            .iter()
            .find(|(case, _)| case == value)
            .map_or(self.otherwise, |&(_, step)| step)
    }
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
    /// One of a device's readings, by its place in what its driver declares, does what the
    /// trigger says.
    Reading {
        device: DeviceId,
        field: usize,
        trigger: Trigger,
    },
}

/// What a reading does to start a script.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Trigger {
    /// A boolean reading turns true.
    TurnsTrue,
    /// A number reading goes above the limit. It can start the script again once it has gone back
    /// down to `rearm`.
    Above { limit: f64, rearm: f64 },
    /// A number reading goes below the limit. It can start the script again once it has gone back
    /// up to `rearm`.
    Below { limit: f64, rearm: f64 },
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
    /// Leaves one of a device's readings, changed and rounded as its block asks.
    Read {
        device: DeviceId,
        /// Which reading, in the order its driver declares them.
        field: usize,
        /// Its type. A reading of another type is a mistake in the driver.
        gives: Type,
        change: Option<Change>,
        places: Places,
    },
    /// Sends a device one of its commands. Each value it takes is in `fixed`, as a block's list
    /// chose it, or taken in order from the values left by the steps before.
    Send {
        device: DeviceId,
        command: &'static Command,
        fixed: Vec<Option<Value>>,
    },
    /// Leaves the value a device was last sent by a command, such as the angle a servo was told,
    /// rounded, or stops the stack with `not_yet` if it hasn't been sent one.
    LastSent {
        device: DeviceId,
        command: &'static str,
        places: Places,
        not_yet: NotYet,
    },
    /// Takes a value and leaves the answer.
    Unary(UnaryOp),
    /// Takes two values and leaves the answer.
    Binary(BinaryOp),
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
    /// Takes this many values, oldest first, and leaves a list of them.
    MakeList {
        item: Item,
        count: usize,
    },
    /// Takes a value, and adds it at the end of a list variable.
    ListAdd(usize),
    /// Takes a position and a list, and leaves the item there.
    ItemOf(Named),
    /// Takes a position and a value, and puts the value there in a list variable.
    ListReplace(usize),
    /// Takes a position, and takes the item there out of a list variable.
    ListDelete(usize),
    /// Takes every item out of a list variable.
    ListClear(usize),
    /// Takes a value, and takes every item equal to it out of a list variable.
    ListRemove(usize),
    /// Takes a value and a position, and puts the value in a list variable there.
    ListInsert(usize),
    /// Takes a list and a value, and leaves where the value comes first in the list.
    PositionOf(Named),
    /// Takes a list, and leaves its last item.
    LastOf(Named),
    /// Takes a list, and leaves one of its items, picked at random.
    RandomOf(Named),
    /// Takes a list of numbers, and leaves one number worked out from all of them.
    Summarize(Named, Summary),
    /// Takes where to count from and to, and how far apart if `by`, and leaves the numbers as a
    /// list.
    Numbers {
        by: bool,
    },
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
    /// Takes a value, and goes to the step of the matching case of this switch.
    Switch(usize),
    /// Ends a loop's pass: goes back, and lets other scripts have a turn.
    NextPass(usize),
    /// Goes back to look again at the next tick.
    LookAgain(usize),
    /// Takes how many times, and goes to this step if that is none.
    Repeat(usize),
    /// Counts one pass, and goes back to this step if there are more.
    RepeatAgain(usize),
    /// Takes a list, and begins going through a copy of it as it is now.
    ForList,
    /// Takes where to count from and to, and how far apart if `by`, and begins going through
    /// those numbers one at a time, without making a list of them.
    ForCount {
        by: bool,
    },
    /// Puts the next item of the list or the count in a variable, or goes to this step if there
    /// are no more.
    ForNext {
        variable: usize,
        end: usize,
    },
    /// Leaves a loop for the step after it, and forgets where the loop was if it keeps count: a
    /// repeat or a for.
    LeaveLoop {
        to: usize,
        repeat: bool,
    },
    Broadcast {
        message: usize,
        wait: bool,
    },
    Stop(Stop),
    /// Takes seconds, then sends a device one of its commands, as [`Does::Send`] does, and undoes
    /// it after that long.
    ForATime {
        device: DeviceId,
        command: &'static Command,
        fixed: Vec<Option<Value>>,
    },
    /// Plays one of the project's tunes with a command that takes a pitch.
    Tune {
        device: DeviceId,
        command: &'static Command,
        tune: usize,
    },
    /// Sends one of the project's Morse codes with a command and these values for "on".
    Morse {
        device: DeviceId,
        command: &'static Command,
        on: &'static [Value],
        code: usize,
    },
    /// The stack is finished.
    End,
}

/// One number worked out from a list of numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Summary {
    /// All of them added up. 0 for an empty list.
    Sum,
    /// The sum divided by how many there are.
    Average,
    /// The smallest of them.
    Smallest,
    /// The largest of them.
    Largest,
}

/// What names the list a step works on, for a message about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Named {
    /// One of the project's variables.
    Variable(usize),
    /// An input of the function the step is in.
    Input(usize),
    /// Another block made it, so it has no name.
    Nothing,
}

/// What a message calls a list that has no name.
pub(crate) const UNNAMED_LIST: &str = "The list";

/// A unit of distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Centimeters.
    Centimeters,
    /// Inches.
    Inches,
}

impl Unit {
    /// How many centimeters are in one.
    #[must_use]
    pub const fn centimeters(self) -> f64 {
        match self {
            Self::Centimeters => 1.0,
            Self::Inches => 2.54,
        }
    }
}

/// A temperature scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    /// Degrees Celsius.
    Celsius,
    /// Degrees Fahrenheit.
    Fahrenheit,
}

impl Scale {
    /// The same temperature in this scale.
    #[must_use]
    pub fn degrees(self, celsius: f64) -> f64 {
        match self {
            Self::Celsius => celsius,
            Self::Fahrenheit => celsius.mul_add(1.8, 32.0),
        }
    }

    /// A temperature in this scale, in degrees Celsius.
    #[must_use]
    pub fn celsius(self, degrees: f64) -> f64 {
        match self {
            Self::Celsius => degrees,
            Self::Fahrenheit => (degrees - 32.0) / 1.8,
        }
    }
}

/// An operation that takes one value and leaves one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnaryOp {
    /// The nearest whole number.
    Round,
    /// The opposite.
    Not,
    /// How many letters a string has.
    Length,
    /// A string with no capitals.
    Lowercase,
    /// The number written in a string.
    ToNumber,
    /// Whether a string is a number.
    IsNumber,
    /// A value written as a string.
    Written,
    /// How many items a list has.
    ListLength,
    /// Whether a list has no items.
    ListIsEmpty,
    /// Each letter of a string, as a list.
    Letters,
    /// A list in order, smallest first.
    SortUp,
    /// A list in order, largest first.
    SortDown,
    /// A list from its last item to its first.
    Reverse,
}

impl UnaryOp {
    /// The answer for this value.
    pub(crate) fn apply(self, value: &Value) -> Result<Value, ZonkError> {
        Ok(match self {
            Self::Round => value.rounded(),
            Self::Not => Value::Boolean(!value.as_boolean()),
            Self::Length => value.length(),
            Self::Lowercase => value.lowercase()?,
            Self::ToNumber => value.to_number()?,
            Self::IsNumber => value.is_number(),
            Self::Written => value.written(),
            Self::ListLength => value.list_length(),
            Self::ListIsEmpty => Value::Boolean(value.as_list().is_none_or(List::is_empty)),
            Self::Letters => value.letters()?,
            Self::SortUp => value.sorted(false),
            Self::SortDown => value.sorted(true),
            Self::Reverse => value.reversed(),
        })
    }
}

/// An operation that takes two values and leaves one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    /// The answer to a sum.
    Math(Math),
    /// Whether a comparison is true.
    Compare(Comparison),
    /// Whether both are true.
    And,
    /// Whether either is true.
    Or,
    /// Two strings joined.
    Join,
    /// A string that many times.
    RepeatString,
    /// Whether the second string is in the first.
    Contains,
    /// A number written with that many decimal places.
    Format,
    /// Whether the second value is one of the first's items.
    ListContains,
    /// Two lists as one.
    ListJoin,
    /// The parts of the first string between each place the second comes.
    Split,
    /// The second value's items written as a string, with the first string between them.
    ListToString,
    /// The letter of the second string at the position the first number gives.
    Letter,
}

impl BinaryOp {
    /// The answer for these values. `random` is for a random number between them.
    pub(crate) fn apply(
        self,
        left: &Value,
        right: &Value,
        random: &mut Random,
    ) -> Result<Value, ZonkError> {
        Ok(match self {
            Self::Math(Math::Plus) => left.plus(right),
            Self::Math(Math::Minus) => left.minus(right),
            Self::Math(Math::Times) => left.times(right),
            Self::Math(Math::Divide) => left.divided_by(right)?,
            Self::Math(Math::Remainder) => left.remainder_of(right)?,
            Self::Math(Math::WholePart) => left.whole_part_of(right)?,
            Self::Math(Math::Random) => {
                Value::number(random.between(left.as_number(), right.as_number()))
            }
            Self::Compare(comparison) => Value::Boolean(comparison.holds(left.compare(right))),
            Self::And => Value::Boolean(left.as_boolean() && right.as_boolean()),
            Self::Or => Value::Boolean(left.as_boolean() || right.as_boolean()),
            Self::Join => left.joined(right)?,
            Self::RepeatString => left.repeated(right)?,
            Self::Contains => left.contains(right),
            Self::Format => left.formatted(right),
            Self::ListContains => {
                Value::Boolean(left.as_list().is_some_and(|list| list.contains(right)))
            }
            Self::ListJoin => left.list_joined(right)?,
            Self::Split => left.split_by(right)?,
            Self::ListToString => right.list_to_string(left)?,
            Self::Letter => right.letter_at(left)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Math {
    Plus,
    Minus,
    Times,
    Divide,
    Remainder,
    WholePart,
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

impl Comparison {
    /// Whether it is true of two values in this order. `None` is for values that can't be put in
    /// order, which are only ever not equal.
    fn holds(self, order: Option<Ordering>) -> bool {
        match self {
            Self::Less => order == Some(Ordering::Less),
            Self::LessOrEqual => order.is_some_and(Ordering::is_le),
            Self::Equal => order == Some(Ordering::Equal),
            Self::NotEqual => order != Some(Ordering::Equal),
            Self::MoreOrEqual => order.is_some_and(Ordering::is_ge),
            Self::More => order == Some(Ordering::Greater),
        }
    }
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
    fn each_operation_gives_its_answer() {
        let mut random = Random::new(1);
        let (two, three) = (Value::number(2.0), Value::number(3.0));
        let math = |math, random: &mut Random| BinaryOp::Math(math).apply(&two, &three, random);
        assert_eq!(math(Math::Plus, &mut random), Ok(Value::number(5.0)));
        assert_eq!(math(Math::Minus, &mut random), Ok(Value::number(-1.0)));
        let between = math(Math::Random, &mut random).unwrap().as_number();
        assert!((2.0..=3.0).contains(&between));
        let less = BinaryOp::Compare(Comparison::Less).apply(&two, &three, &mut random);
        assert_eq!(less, Ok(Value::Boolean(true)));
        let both = BinaryOp::And.apply(&Value::Boolean(true), &Value::Boolean(false), &mut random);
        assert_eq!(both, Ok(Value::Boolean(false)));
        assert_eq!(
            UnaryOp::Not.apply(&Value::Boolean(true)),
            Ok(Value::Boolean(false))
        );
        assert_eq!(
            UnaryOp::Round.apply(&Value::number(2.5)),
            Ok(Value::number(3.0))
        );
    }

    #[test]
    fn values_that_cant_be_put_in_order_are_only_not_equal() {
        for comparison in [
            Comparison::Less,
            Comparison::LessOrEqual,
            Comparison::Equal,
            Comparison::NotEqual,
            Comparison::MoreOrEqual,
            Comparison::More,
        ] {
            assert_eq!(
                comparison.holds(None),
                comparison == Comparison::NotEqual,
                "{comparison:?}"
            );
        }
        assert!(Comparison::LessOrEqual.holds(Some(Ordering::Equal)));
        assert!(!Comparison::More.holds(Some(Ordering::Equal)));
    }

    #[test]
    fn a_device_is_its_place_in_the_list() {
        let third = DeviceId::new(2);
        assert_eq!(third.index(), 2);
        assert_eq!(third.to_string(), "2");
        assert!(DeviceId::new(0) < third);
    }
}
