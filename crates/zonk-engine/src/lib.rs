//! Reads the projects that the block editor saves, and runs them.
//!
//! [`Program::read`] turns a project into steps. [`Run`] runs them on some [`Devices`].

mod compile;
mod music;
mod program;
mod project;
mod random;
mod run;
mod script;
#[cfg(test)]
mod testing;
mod value;
mod world;

pub use compile::{Action, Catalog, ModuleBlock};
pub use program::{Device, DeviceId, Problem, Program};
pub use project::{Block, Field, Project, Tune, Variable};
pub use run::{Doing, Inside, Next, Run, Stack};
pub use value::Value;
pub use world::{Act, Devices, Reading, Report};
