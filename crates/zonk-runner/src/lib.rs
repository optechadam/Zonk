//! Runs several projects at once, each on its own thread. A project holds a lease on every socket
//! it uses until it ends, so two projects never share one.

mod connect;
mod error;
mod event;
mod live;
mod recorder;
mod runner;
mod thread;

pub use connect::Connected;
pub use error::{Broke, RunError};
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::{CHOSEN_NAMES, every_error};
pub use event::{Event, EventKind, StartedBy, StoppedBy};
pub use live::{
    CallNow, DoingNow, InsideNow, Lease, Live, LiveProblem, Measured, Phase, QuestionNow,
    ReadingNow, RunId, Running, StackNow, ValueNow, VariableNow,
};
pub use recorder::{Recorder, record};
pub use runner::{Edited, Refused, Request, Runner};
