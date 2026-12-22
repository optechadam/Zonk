//! Reads module files, which describe things to plug in, and connects their parts to a board.

mod connect;
mod error;
mod file;

pub use connect::Connected;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use error::{BlockFault, Fault, ModuleError};
pub use file::{BlockText, Module, Modules, PART_ICONS, Part, Signal, SocketKind};
