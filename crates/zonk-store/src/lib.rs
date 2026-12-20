//! Keeps projects on disk, with checkpoints to go back to, a trash and a log for each one.

mod checkpoints;
mod files;
mod log;
mod project;
mod stamp;
mod store;

pub use checkpoints::{Checkpoint, Kind};
pub use files::{Readers, write_whole};
pub use log::{Entry, Log};
pub use project::{Project, Summary};
pub use stamp::Stamp;
pub use store::Store;
