//! What a running project is doing now, for the pages that show it.

use std::{
    collections::{BTreeSet, VecDeque},
    time::Duration,
};

use serde::Serialize;
use zonk_engine::{Call, Doing, Inside, Reading, Value};

const MOST_PROBLEMS: usize = 20;
const MOST_LINES: usize = 50;
/// What a page can show of the console without asking for more. Older lines it already has.
const MOST_PRINTED: usize = 100;

/// Names one run, so an old page can't stop a newer one.
pub type RunId = u64;

/// A socket that a project has to itself, and what is plugged in there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Lease {
    /// The name printed on the board.
    pub socket: String,
    /// The module's name.
    pub module: String,
}

/// What a project is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Scripts are running, or waiting for something to happen.
    Running,
    /// The scripts are done, but a light or tone is still on.
    KeepingOn,
    /// Someone stopped it.
    Stopped,
    /// It had nothing left to do.
    Finished,
}

/// A problem that happened since the project started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LiveProblem {
    /// The block it happened on.
    pub block: Option<String>,
    /// What to tell the kid.
    pub message: String,
}

/// What a sensor says now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReadingNow {
    /// The name printed on the board.
    pub socket: String,
    /// The module's name.
    pub module: String,
    /// What it measured. `None` if it doesn't answer, or hasn't yet.
    pub value: Option<Measured>,
}

/// One measurement.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Measured {
    /// On or pressed.
    On(bool),
    /// A distance in centimeters.
    Centimeters(f64),
    /// A level from 0 to 100.
    Level(f64),
    /// A temperature in degrees Celsius, and the humidity from 0 to 100 percent.
    Air {
        /// Degrees Celsius.
        celsius: f64,
        /// Relative humidity.
        humidity: f64,
    },
}

impl Measured {
    pub(crate) const fn from(reading: Reading) -> Option<Self> {
        match reading {
            Reading::NotReady => None,
            Reading::On(on) => Some(Self::On(on)),
            Reading::Distance(centimeters) => Some(Self::Centimeters(centimeters)),
            Reading::Level(level) => Some(Self::Level(level)),
            Reading::Air { celsius, humidity } => Some(Self::Air { celsius, humidity }),
        }
    }
}

/// What a project holds and what each stack is doing, for the debugger.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InsideNow {
    /// Whether it is paused, going one block at a time.
    pub paused: bool,
    /// The block the next step does.
    pub next_block: Option<String>,
    /// Each variable, in the order the blocks use them.
    pub variables: Vec<VariableNow>,
    /// Each stack.
    pub stacks: Vec<StackNow>,
    /// What the timer block would give, in seconds.
    pub timer: f64,
    /// In slow motion, the wait before each block, in seconds.
    pub slow: Option<f64>,
    /// Whether the stack that does the next block is inside a function, so Step out can leave it.
    pub can_step_out: bool,
    /// The question an answer typed in the console is for, if a stack is asking.
    pub asking: Option<QuestionNow>,
}

/// A question that a stack printed in the console and waits for an answer to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuestionNow {
    /// The question.
    pub text: String,
    /// Whether the answer must be a number.
    pub number: bool,
}

/// A variable and what it holds now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VariableNow {
    /// The name the kid gave it.
    pub name: String,
    /// Its type and value.
    #[serde(flatten)]
    pub value: ValueNow,
}

/// A value and its type.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum ValueNow {
    /// A number.
    Number(f64),
    /// A string.
    String(String),
    /// True or false.
    Boolean(bool),
}

impl From<Value> for ValueNow {
    fn from(value: Value) -> Self {
        match value {
            Value::Number(number) => Self::Number(number),
            Value::String(text) => Self::String(text),
            Value::Boolean(truth) => Self::Boolean(truth),
        }
    }
}

/// One stack, and what it is doing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StackNow {
    /// Its event block.
    pub top: String,
    /// What it is doing.
    pub doing: DoingNow,
    /// For a wait, a note or a flash: the seconds left, to a tenth.
    pub seconds_left: Option<f64>,
    /// The block it is on, if it is running.
    pub block: Option<String>,
    /// The functions it is in, the innermost first: its call stack.
    pub calls: Vec<CallNow>,
}

/// A function that a stack is in: one frame of its call stack.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CallNow {
    /// The function's name.
    pub function: String,
    /// The block that used it.
    pub block: String,
    /// The function's own copy of each input.
    pub inputs: Vec<VariableNow>,
}

impl From<Call> for CallNow {
    fn from(call: Call) -> Self {
        Self {
            function: call.function,
            block: call.block,
            inputs: call
                .inputs
                .into_iter()
                .map(|(name, value)| VariableNow {
                    name,
                    value: value.into(),
                })
                .collect(),
        }
    }
}

/// What a stack is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DoingNow {
    /// Its event hasn't happened, or it finished.
    NotRunning,
    /// Doing its blocks.
    Running,
    /// Paused before its block.
    Paused,
    /// In a wait block.
    Waiting,
    /// Playing a note or flashing.
    Sound,
    /// Waiting for the stacks that got its message.
    WaitingForStacks,
    /// Waiting for an answer typed in the console.
    Asking,
}

impl From<Inside> for InsideNow {
    fn from(inside: Inside) -> Self {
        let tenths = |left: Duration| Some((left.as_secs_f64() * 10.0).round() / 10.0);
        Self {
            paused: inside.paused,
            next_block: inside.next_block,
            variables: inside
                .variables
                .into_iter()
                .map(|(name, value)| VariableNow {
                    name,
                    value: value.into(),
                })
                .collect(),
            stacks: inside
                .stacks
                .into_iter()
                .map(|stack| {
                    let (doing, seconds_left) = match stack.doing {
                        Doing::NotRunning => (DoingNow::NotRunning, None),
                        Doing::Running => (DoingNow::Running, None),
                        Doing::Paused => (DoingNow::Paused, None),
                        Doing::Waiting(left) => (DoingNow::Waiting, tenths(left)),
                        Doing::Sound(left) => (DoingNow::Sound, tenths(left)),
                        Doing::WaitingForStacks => (DoingNow::WaitingForStacks, None),
                        Doing::Asking => (DoingNow::Asking, None),
                    };
                    StackNow {
                        top: stack.top,
                        doing,
                        seconds_left,
                        block: stack.block,
                        calls: stack.calls.into_iter().map(CallNow::from).collect(),
                    }
                })
                .collect(),
            timer: (inside.timer.as_secs_f64() * 100.0).round() / 100.0,
            slow: inside
                .slow
                .map(|gap| (gap.as_secs_f64() * 100.0).round() / 100.0),
            can_step_out: inside.can_step_out,
            asking: inside.asking.map(|question| QuestionNow {
                text: question.text,
                number: question.number,
            }),
        }
    }
}

/// What is happening in one run, or how it ended.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Live {
    /// The run.
    pub run: RunId,
    /// What it is doing.
    pub phase: Phase,
    /// What it holds and what each stack is doing, for the debugger. `None` once it has ended.
    pub inside: Option<InsideNow>,
    /// The blocks that were busy a moment ago.
    pub blocks: BTreeSet<String>,
    /// What its sensors say.
    pub readings: Vec<ReadingNow>,
    /// The newest problems, oldest first.
    pub problems: VecDeque<LiveProblem>,
    /// The newest lines it wrote in its log, oldest first.
    pub lines: VecDeque<String>,
    /// The newest lines it printed in the console, oldest first.
    pub console: VecDeque<String>,
    /// How many lines it has printed, so a page can tell which are new.
    pub printed: u64,
    /// How it ended, in words for the kid, such as "Stopped, because the blocks changed." `None`
    /// while it runs.
    pub ended: Option<String>,
}

impl Live {
    pub(crate) const fn new(run: RunId) -> Self {
        Self {
            run,
            phase: Phase::Running,
            inside: None,
            blocks: BTreeSet::new(),
            readings: Vec::new(),
            problems: VecDeque::new(),
            lines: VecDeque::new(),
            console: VecDeque::new(),
            printed: 0,
            ended: None,
        }
    }

    pub(crate) fn add_problem(&mut self, problem: LiveProblem) {
        // The same problem again moves to the end, so it doesn't push out different ones.
        self.problems.retain(|other| *other != problem);
        self.problems.push_back(problem);
        if self.problems.len() > MOST_PROBLEMS {
            self.problems.pop_front();
        }
    }

    pub(crate) fn add_line(&mut self, line: String) {
        self.lines.push_back(line);
        if self.lines.len() > MOST_LINES {
            self.lines.pop_front();
        }
    }

    pub(crate) fn add_printed(&mut self, line: String) {
        self.printed = self.printed.saturating_add(1);
        self.console.push_back(line);
        if self.console.len() > MOST_PRINTED {
            self.console.pop_front();
        }
    }
}

/// A project that is running.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Running {
    /// The run.
    pub run: RunId,
    /// The project's ID.
    pub project: String,
    /// The project's name when it started.
    pub name: String,
    /// What it is doing.
    pub phase: Phase,
    /// What it has to itself.
    pub uses: Vec<Lease>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_newest_problems_and_lines_are_kept() {
        let mut live = Live::new(1);
        let problem = |number: usize| LiveProblem {
            block: None,
            message: number.to_string(),
        };
        for number in 0..60 {
            live.add_problem(problem(number));
            live.add_line(number.to_string());
        }
        assert_eq!((live.problems.len(), live.lines.len()), (20, 50));
        live.add_problem(problem(45));
        assert_eq!(live.problems.len(), 20);
        assert_eq!(live.problems[19], problem(45));
        assert_eq!(live.lines[49], "59");
    }

    #[test]
    fn the_console_keeps_the_newest_lines_and_counts_them_all() {
        let mut live = Live::new(1);
        for number in 0..150 {
            live.add_printed(number.to_string());
        }
        assert_eq!(live.console.len(), 100);
        assert_eq!(live.console[0], "50");
        assert_eq!(live.printed, 150);
    }
}
