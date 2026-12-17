//! Reads the projects that the block editor saves, and works out what their blocks mean.

mod compile;
mod music;
mod program;
mod project;
#[cfg(test)]
mod testing;
mod value;

pub use compile::{Action, Catalog, ModuleBlock};
pub use program::{Device, DeviceId, Problem, Program};
pub use project::{Block, Field, Project, Tune, Variable};
pub use value::Value;
