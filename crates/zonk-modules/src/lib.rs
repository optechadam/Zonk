//! Reads module files, which describe things to plug in. `zonk-runner` connects their parts to a
//! board while a project runs.

mod error;
mod file;

#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use error::{BlockFault, Fault, ModuleError};
pub use file::{BlockText, Module, Modules, PART_ICONS, Part, Signal};
pub use zonk_board::SocketKind;
