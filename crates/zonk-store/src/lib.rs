//! Keeps projects on disk, with checkpoints to go back to, a trash and a log for each one.

mod checkpoints;
mod error;
mod files;
mod id;
mod log;
mod project;
mod stamp;
mod store;

pub use checkpoints::{Checkpoint, Kind};
pub use error::StoreError;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use id::ProjectId;
pub use log::{Entry, EntryKind};
pub use project::{LONGEST_NAME, Project, Summary};
pub use stamp::Stamp;
pub use store::Store;
