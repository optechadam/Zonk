//! What happens to running projects, for their logs.

use std::{collections::BTreeSet, time::Duration};

use serde::Serialize;

/// Something that happened to a running project.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// The project's ID.
    pub project: String,
    /// Seconds since it started.
    pub seconds: f64,
    /// What happened.
    pub kind: EventKind,
    /// It in words.
    pub text: String,
    /// For a problem: its code and technical detail.
    pub detail: Option<String>,
    /// The block it happened on.
    pub block: Option<String>,
}

/// What sort of thing happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// It started.
    Started,
    /// Someone stopped it.
    Stopped,
    /// It had nothing left to do.
    Finished,
    /// A script stopped.
    Problem,
    /// An output may still be on. Only ending the program can make it safe.
    NotSafe,
    /// A lost sensor answers again.
    SensorBack,
    /// A "write in the log" block.
    Wrote,
    /// Lines were left out.
    LinesSkipped,
}

impl EventKind {
    /// The name used in logs.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Stopped => "stopped",
            Self::Finished => "finished",
            Self::Problem => "problem",
            Self::NotSafe => "not_safe",
            Self::SensorBack => "sensor_back",
            Self::Wrote => "wrote",
            Self::LinesSkipped => "lines_skipped",
        }
    }
}

/// What started a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartedBy {
    /// The ZONK! button.
    Zonk,
    /// The Step button. The project pauses before each block.
    Step,
    /// The Pi turning on.
    Pi,
}

impl StartedBy {
    pub(crate) const fn words(self) -> &'static str {
        match self {
            Self::Zonk => "Started with ZONK!",
            Self::Step => "Started, one step at a time.",
            Self::Pi => "Started because the Pi turned on.",
        }
    }
}

/// What someone asks of a project that is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ask {
    Stop(StoppedBy),
    /// To pause every stack before its next block.
    Pause,
    /// To do one block and pause, or only to pause if it isn't going step by step yet.
    Step,
    /// Like `Step`, but a function the block uses runs whole.
    StepOver,
    /// To run to the end of the function the next block is in, and pause after it.
    StepOut,
    /// To run on until the next breakpoint.
    KeepGoing,
    /// The blocks to pause before, in place of the ones before.
    Breakpoints(BTreeSet<String>),
    /// To go in slow motion, waiting this long before each block, or at full speed.
    Slow(Option<Duration>),
    /// An answer typed in the console, for the oldest question.
    Answer(String),
}

/// What stopped a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoppedBy {
    /// The Stop button.
    Stop,
    /// The "Stop everything" button.
    StopEverything,
    /// ZONK! was pressed again.
    Restart,
    /// The project was deleted.
    Deleted,
    /// Zonk itself is stopping.
    Shutdown,
    /// Its blocks were changed, so it no longer runs what they say.
    Changed,
}

impl StoppedBy {
    pub(crate) const fn words(self) -> &'static str {
        match self {
            Self::Stop => "Stopped.",
            Self::StopEverything => "Stopped, along with everything else.",
            Self::Restart => "Stopped, to start again.",
            Self::Deleted => "Stopped, because the project was deleted.",
            Self::Shutdown => "Stopped, because Zonk was turned off.",
            Self::Changed => "Stopped, because the blocks changed.",
        }
    }
}
