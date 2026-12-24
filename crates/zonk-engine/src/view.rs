//! What a debugger sees of a running project: its variables, and what each stack is doing.

use std::time::Duration;

use crate::value::Value;

/// What a project holds and what each stack is doing, for a debugger.
#[derive(Debug, Clone, PartialEq)]
pub struct Inside {
    /// Whether it is paused, going one block at a time.
    pub paused: bool,
    /// The block the next step does.
    pub next_block: Option<String>,
    /// Each variable's name and value.
    pub variables: Vec<(String, Value)>,
    /// Each stack, in the order they were read.
    pub stacks: Vec<Stack>,
    /// The time the timer block would give.
    pub timer: Duration,
    /// In slow motion, how long each stack waits before each block.
    pub slow: Option<Duration>,
    /// Whether the stack that does the next block is inside a function.
    pub can_step_out: bool,
    /// The question that the next answer typed in the console is for.
    pub asking: Option<Question>,
}

/// A question that "ask" or "ask for a number" printed, waiting for an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The question, as it was printed.
    pub text: String,
    /// Whether the answer must be a number.
    pub number: bool,
}

/// One stack, as a debugger shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stack {
    /// Its event block.
    pub top: String,
    /// What it is doing.
    pub doing: Doing,
    /// The block it is on, if it is running.
    pub block: Option<String>,
    /// The functions it is in, the innermost first: its call stack.
    pub calls: Vec<Call>,
    /// The item of a list that its last block read or changed, if it named the list.
    pub touched: Option<Touched>,
}

/// An item of a list that a block read or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Touched {
    /// The list it is in.
    pub list: Listed,
    /// Its position, counting from 0.
    pub position: usize,
}

/// A list that has a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    /// A variable, by its place in [`Inside::variables`].
    Variable(usize),
    /// An input of the innermost function the stack is in, by its place in [`Call::inputs`].
    Input(usize),
}

/// A function that a stack is in, as a debugger shows it: one frame of the call stack.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// The function's name.
    pub function: String,
    /// The block that used it.
    pub block: String,
    /// Each input's name, and the value of the function's own copy.
    pub inputs: Vec<(String, Value)>,
}

/// What a stack is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    /// It isn't running, because its event hasn't happened or it finished.
    NotRunning,
    /// It is doing its blocks.
    Running,
    /// It is paused before its block.
    Paused,
    /// It is in a wait block, with this much left.
    Waiting(Duration),
    /// It is playing a note or flashing, with this much left.
    Sound(Duration),
    /// It sent a message and waits for the stacks that got it.
    WaitingForStacks,
    /// It asked a question and waits for an answer.
    Asking,
}
