//! Runs several projects at once, each on its own thread. A project holds a lease on every socket
//! it uses until it ends, so two projects never share one.

mod connect;
mod error;
mod event;
mod live;
mod recorder;
mod run_of;
mod runner;
mod terminal;
mod thread;

pub use connect::Connected;
pub use error::{Broke, RunError};
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::{CHOSEN_NAMES, every_error};
pub use event::{Caller, Event, EventKind, StartedBy, StoppedBy};
pub use recorder::{NotSafeLogged, Recorder, record};
pub use run_of::RunOf;
pub use runner::{Edited, Refused, Request, Runner, clash};
pub use terminal::{Watched, terminal_line, watch};
