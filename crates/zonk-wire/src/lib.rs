//! What a running project is doing now, and what the HTTP API takes and sends, as the JSON that
//! the editor's pages read and that other Zonk programs can read too. Only the types and the
//! limits on what they keep: no I/O, and no other Zonk crate.

pub mod api;
pub mod messages;

use std::collections::{BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

const MOST_PROBLEMS: usize = 20;
const MOST_LINES: usize = 50;
/// What a page can show of the console without asking for more. Older lines it already has.
const MOST_PRINTED: usize = 100;

/// Names one run, so an old page can't stop a newer one. In JSON it is a number.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct RunId(u64);

impl RunId {
    /// The run with this number.
    #[must_use]
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// Its number.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// The run after this one.
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

impl std::fmt::Display for RunId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

/// A socket that a project has to itself, and what is plugged in there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    /// The name printed on the board.
    pub socket: String,
    /// The module's name.
    pub module: String,
}

/// What a project is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

impl Phase {
    /// Whether the project still has its sockets.
    #[must_use]
    pub const fn active(self) -> bool {
        matches!(self, Self::Running | Self::KeepingOn)
    }
}

/// A problem that happened since the project started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveProblem {
    /// The block it happened on.
    pub block: Option<String>,
    /// What to tell the kid.
    pub message: String,
}

/// What a sensor says now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingNow {
    /// The name printed on the board.
    pub socket: String,
    /// The module's name.
    pub module: String,
    /// What it measured, ready to show, in every unit it is shown in. Empty if it doesn't answer,
    /// or hasn't yet.
    pub shown: Vec<Shown>,
}

/// One thing a sensor measured, ready to show: a label if it needs one, the value and its unit,
/// such as "humidity", "40" and "%". A page shows them in that order, with a space between
/// them, except before a unit that is a symbol such as °C or %.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    /// What it is, if the unit doesn't say. Empty if it needs nothing.
    pub label: String,
    /// The value, rounded the way it is shown.
    pub value: String,
    /// The unit. Empty if it has none.
    pub unit: String,
}

impl Shown {
    /// A value with a unit.
    #[must_use]
    pub fn new(value: String, unit: &str) -> Self {
        Self {
            label: String::new(),
            value,
            unit: unit.into(),
        }
    }

    /// The same, with a label before it.
    #[must_use]
    pub fn labeled(self, label: &str) -> Self {
        Self {
            label: label.into(),
            ..self
        }
    }
}

/// What a project holds and what each stack is doing, for the debugger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionNow {
    /// The question.
    pub text: String,
    /// Whether the answer must be a number.
    pub number: bool,
}

/// A variable and what it holds now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VariableNow {
    /// The name the kid gave it.
    pub name: String,
    /// Its type and value.
    #[serde(flatten)]
    pub value: ValueNow,
    /// The position of the item of this list that the last block read or changed, counting from
    /// 0. Left out when it touched none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub touched: Option<usize>,
}

/// A value and its type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum ValueNow {
    /// A number.
    Number(f64),
    /// A string.
    String(String),
    /// True or false.
    Boolean(bool),
    /// A list of numbers, in order.
    ListOfNumbers(Vec<f64>),
    /// A list of strings, in order.
    ListOfStrings(Vec<String>),
    /// A list of booleans, in order.
    ListOfBooleans(Vec<bool>),
}

/// One stack, and what it is doing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallNow {
    /// The function's name.
    pub function: String,
    /// The block that used it.
    pub block: String,
    /// The function's own copy of each input.
    pub inputs: Vec<VariableNow>,
}

/// What a stack is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// What is happening in one run, or how it ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// A run that has just started, with nothing to show yet.
    #[must_use]
    pub const fn new(run: RunId) -> Self {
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

    /// Adds a problem, keeping the newest 20. The same problem again moves to the end.
    pub fn add_problem(&mut self, problem: LiveProblem) {
        // So it doesn't push out different ones.
        self.problems.retain(|other| *other != problem);
        self.problems.push_back(problem);
        if self.problems.len() > MOST_PROBLEMS {
            self.problems.pop_front();
        }
    }

    /// Adds a line written in the log, keeping the newest 50.
    pub fn add_line(&mut self, line: String) {
        self.lines.push_back(line);
        if self.lines.len() > MOST_LINES {
            self.lines.pop_front();
        }
    }

    /// Adds a line printed in the console, keeping the newest 100, and counts it.
    pub fn add_printed(&mut self, line: String) {
        self.printed = self.printed.saturating_add(1);
        self.console.push_back(line);
        if self.console.len() > MOST_PRINTED {
            self.console.pop_front();
        }
    }
}

/// A project that is running.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    fn a_run_is_a_number_that_counts_up() {
        let first = RunId::default().next();
        assert_eq!(first, RunId::new(1));
        assert_eq!(first.next().get(), 2);
        assert_eq!(first.to_string(), "1");
        assert_eq!(serde_json::to_string(&first).unwrap(), "1");
        assert_eq!(serde_json::from_str::<RunId>("7").unwrap(), RunId::new(7));
        assert_eq!(RunId::new(u64::MAX).next(), RunId::new(u64::MAX));
    }

    #[test]
    fn only_the_newest_problems_and_lines_are_kept() {
        let mut live = Live::new(RunId::new(1));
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
        let mut live = Live::new(RunId::new(1));
        for number in 0..150 {
            live.add_printed(number.to_string());
        }
        assert_eq!(live.console.len(), 100);
        assert_eq!(live.console[0], "50");
        assert_eq!(live.printed, 150);
    }

    #[test]
    fn a_project_has_its_sockets_until_it_ends() {
        let active = [
            Phase::Running,
            Phase::KeepingOn,
            Phase::Stopped,
            Phase::Finished,
        ]
        .map(Phase::active);
        assert_eq!(active, [true, true, false, false]);
    }

    /// A run with one of everything, as a page gets it.
    fn busy() -> Live {
        let mut live = Live::new(RunId::new(7));
        live.phase = Phase::KeepingOn;
        live.blocks.insert("beep".into());
        live.readings = vec![
            ReadingNow {
                socket: "D22".into(),
                module: "distance".into(),
                shown: vec![Shown::new("12.5".into(), "cm")],
            },
            ReadingNow {
                socket: "D18".into(),
                module: "temp_humidity".into(),
                shown: vec![
                    Shown::new("21.0".into(), "°C"),
                    Shown::new("69.8".into(), "°F"),
                    Shown::new("40".into(), "%").labeled("humidity"),
                ],
            },
        ];
        live.add_problem(LiveProblem {
            block: Some("beep".into()),
            message: "I can't hear the buzzer.".into(),
        });
        live.add_line("started".into());
        live.add_printed("hello Zonk".into());
        let variable = |name: &str, value| VariableNow {
            name: name.into(),
            value,
            touched: None,
        };
        live.inside = Some(InsideNow {
            paused: true,
            next_block: Some("beep".into()),
            variables: vec![
                variable("score", ValueNow::Number(3.0)),
                variable("name", ValueNow::String("Rev".into())),
                variable("done", ValueNow::Boolean(false)),
            ],
            stacks: vec![StackNow {
                top: "start".into(),
                doing: DoingNow::WaitingForStacks,
                seconds_left: Some(0.5),
                block: Some("beep".into()),
                calls: vec![CallNow {
                    function: "blink".into(),
                    block: "call".into(),
                    inputs: vec![variable("times", ValueNow::Number(2.0))],
                }],
            }],
            timer: 1.25,
            slow: None,
            can_step_out: true,
            asking: Some(QuestionNow {
                text: "How old are you?".into(),
                number: true,
            }),
        });
        live
    }

    #[test]
    fn a_list_is_one_more_kind_of_value() {
        for (value, wanted) in [
            (
                ValueNow::ListOfNumbers(vec![3.0, 1.5]),
                serde_json::json!({"name": "it", "type": "list_of_numbers", "value": [3.0, 1.5]}),
            ),
            (
                ValueNow::ListOfStrings(vec!["R".into(), "B".into()]),
                serde_json::json!({"name": "it", "type": "list_of_strings", "value": ["R", "B"]}),
            ),
            (
                ValueNow::ListOfBooleans(vec![true]),
                serde_json::json!({"name": "it", "type": "list_of_booleans", "value": [true]}),
            ),
            (
                ValueNow::ListOfNumbers(Vec::new()),
                serde_json::json!({"name": "it", "type": "list_of_numbers", "value": []}),
            ),
        ] {
            let variable = VariableNow {
                name: "it".into(),
                value,
                touched: None,
            };
            let json = serde_json::to_value(&variable).unwrap();
            assert_eq!(json, wanted);
            assert_eq!(
                serde_json::from_value::<VariableNow>(json).unwrap(),
                variable
            );
        }
    }

    #[test]
    fn a_list_says_which_item_the_last_block_touched() {
        let variable = VariableNow {
            name: "scores".into(),
            value: ValueNow::ListOfNumbers(vec![3.0, 1.0, 4.0]),
            touched: Some(2),
        };
        let json = serde_json::to_value(&variable).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "name": "scores", "type": "list_of_numbers", "value": [3.0, 1.0, 4.0], "touched": 2
            })
        );
        assert_eq!(
            serde_json::from_value::<VariableNow>(json).unwrap(),
            variable
        );
        // A value that touched nothing has no such key, and reads back that way.
        let plain = serde_json::json!({"name": "count", "type": "number", "value": 1.0});
        let read: VariableNow = serde_json::from_value(plain.clone()).unwrap();
        assert_eq!(read.touched, None);
        assert_eq!(serde_json::to_value(&read).unwrap(), plain);
    }

    #[test]
    fn pages_get_this_json() {
        let json = serde_json::to_value(busy()).unwrap();
        let wanted = serde_json::json!({
            "run": 7,
            "phase": "keeping_on",
            "inside": {
                "paused": true,
                "next_block": "beep",
                "variables": [
                    {"name": "score", "type": "number", "value": 3.0},
                    {"name": "name", "type": "string", "value": "Rev"},
                    {"name": "done", "type": "boolean", "value": false},
                ],
                "stacks": [{
                    "top": "start",
                    "doing": "waiting_for_stacks",
                    "seconds_left": 0.5,
                    "block": "beep",
                    "calls": [{
                        "function": "blink",
                        "block": "call",
                        "inputs": [{"name": "times", "type": "number", "value": 2.0}],
                    }],
                }],
                "timer": 1.25,
                "slow": null,
                "can_step_out": true,
                "asking": {"text": "How old are you?", "number": true},
            },
            "blocks": ["beep"],
            "readings": [
                {
                    "socket": "D22",
                    "module": "distance",
                    "shown": [{"label": "", "value": "12.5", "unit": "cm"}],
                },
                {
                    "socket": "D18",
                    "module": "temp_humidity",
                    "shown": [
                        {"label": "", "value": "21.0", "unit": "°C"},
                        {"label": "", "value": "69.8", "unit": "°F"},
                        {"label": "humidity", "value": "40", "unit": "%"},
                    ],
                },
            ],
            "problems": [{"block": "beep", "message": "I can't hear the buzzer."}],
            "lines": ["started"],
            "console": ["hello Zonk"],
            "printed": 1,
            "ended": null,
        });
        assert_eq!(json, wanted);
        let running = Running {
            run: RunId::new(7),
            project: "a1".into(),
            name: "Doorbell".into(),
            phase: Phase::Running,
            uses: vec![Lease {
                socket: "D5".into(),
                module: "buzzer".into(),
            }],
        };
        assert_eq!(
            serde_json::to_value(running).unwrap(),
            serde_json::json!({
                "run": 7,
                "project": "a1",
                "name": "Doorbell",
                "phase": "running",
                "uses": [{"socket": "D5", "module": "buzzer"}],
            })
        );
    }

    #[test]
    fn another_program_can_read_what_pages_get() {
        let live = busy();
        let text = serde_json::to_string(&live).unwrap();
        assert_eq!(serde_json::from_str::<Live>(&text).unwrap(), live);
        let on =
            r#"{"socket":"D16","module":"button","shown":[{"label":"","value":"on","unit":""}]}"#;
        let reading: ReadingNow = serde_json::from_str(on).unwrap();
        assert_eq!(reading.shown, [Shown::new("on".into(), "")]);
    }
}
