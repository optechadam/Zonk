//! What happens to running projects, for their logs.

use std::{collections::BTreeSet, time::Duration};

use zonk_store::Entry;

/// Something that happened to a running project: the line for its log.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// The project's ID.
    pub project: String,
    /// What happened.
    pub entry: Entry,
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
    /// `zonk run`, typed in a terminal.
    Terminal,
}

impl StartedBy {
    pub(crate) const fn words(self) -> &'static str {
        match self {
            Self::Zonk => "Started with ZONK!",
            Self::Step => "Started, one step at a time.",
            Self::Pi => "Started because the Pi turned on.",
            Self::Terminal => "Started from the terminal.",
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
    /// It asked a question in a terminal that nobody can type in any more.
    NothingToAnswer,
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
            Self::NothingToAnswer => "Stopped, because nothing is left to answer.",
        }
    }
}
