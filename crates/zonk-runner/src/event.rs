//! What happens to running projects, for their logs.

use std::{
    collections::BTreeSet,
    time::{Duration, SystemTime},
};

use zonk_errors::words;
use zonk_wire::api::PageId;

use crate::RunOf;

/// Something that happened to a running project, for whoever follows the runs: the log, or a
/// terminal.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// What the run is of.
    pub of: RunOf,
    /// Seconds since the project started.
    pub seconds: f64,
    /// When it happened. The log may write it down seconds later, while the card is busy.
    pub when: SystemTime,
    /// What happened.
    pub kind: EventKind,
    /// The words to show.
    pub text: String,
    /// For a problem: its code and technical detail. For a start or a stop: who asked.
    pub detail: Option<String>,
    /// The block it is about.
    pub block: Option<String>,
}

/// What sort of thing happened to a running project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    /// A line printed in the console. It is for whoever is watching the run, and is never kept
    /// in a log.
    Printed,
    /// Its blocks are done, but a part is still on, so it runs until it is stopped. Its words are
    /// for a terminal: the log never keeps it, and the editor shows "Still on" from the run's
    /// phase.
    KeepingOn,
}

/// Who asked for something: to start a project or to stop one. It goes in the detail of the
/// log line, for whoever is looking for a cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    /// A page of the editor, by the name it gave itself.
    Page(PageId),
    /// Someone who asked over the network and gave no page's name.
    Unnamed,
    /// Zonk itself: the Pi turned on, Zonk is turning off, or it follows from something else.
    Pi,
    /// Someone at a terminal, with `zonk run`.
    Terminal,
}

impl std::fmt::Display for Caller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Page(page) => write!(f, "page {page}"),
            Self::Unnamed => f.write_str("a request that named no page"),
            Self::Pi => f.write_str("Zonk itself"),
            Self::Terminal => f.write_str("the terminal"),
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
    /// `zonk run`, typed in a terminal.
    Terminal,
}

impl StartedBy {
    pub(crate) const fn words(self) -> &'static str {
        match self {
            Self::Zonk => words::STARTED_WITH_ZONK,
            Self::Step => words::STARTED_STEP_BY_STEP,
            Self::Pi => words::STARTED_BY_THE_PI,
            Self::Terminal => words::STARTED_FROM_THE_TERMINAL,
        }
    }
}

/// What someone asks of a project that is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ask {
    Stop(StoppedBy, Caller),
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
            Self::Stop => words::STOPPED,
            Self::StopEverything => words::STOPPED_WITH_EVERYTHING,
            Self::Restart => words::STOPPED_TO_START_AGAIN,
            Self::Deleted => words::STOPPED_DELETED,
            Self::Shutdown => words::STOPPED_ZONK_TURNED_OFF,
            Self::Changed => words::STOPPED_BLOCKS_CHANGED,
            Self::NothingToAnswer => words::STOPPED_NOTHING_TO_ANSWER,
        }
    }
}
