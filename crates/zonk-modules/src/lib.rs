//! Reads module files, which describe things to plug in. `zonk-runner` connects their parts to a
//! board while a project runs.

mod drivers;
mod error;
mod file;
mod folder;

#[cfg(any(test, feature = "test-fixtures"))]
pub use drivers::every_error as driver_errors;
pub use drivers::{
    Action, Connect, DRIVERS, Driver, PART, Part, Signal, StandardBlock, check_part, one_pin,
    one_timed_pin,
};
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use error::{BlockFault, Fault, ModuleError};
pub use file::{BlockText, Module, Modules, PART_ICONS, Piece};
pub use folder::module_files_in;
pub use zonk_board::SocketKind;
