//! Runs several projects at once, each on its own thread. A project holds a lease on every socket
//! it uses until it ends, so two projects never share one.

mod event;
mod live;
mod runner;
mod thread;

pub use event::{Event, EventKind, StartedBy, StoppedBy};
pub use live::{Lease, Live, LiveProblem, Measured, Phase, ReadingNow, RunId, Running};
pub use runner::{Refused, Request, Runner};
