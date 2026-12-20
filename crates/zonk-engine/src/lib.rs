//! Reads the projects that the block editor saves, and runs them.
//!
//! [`Program::read`] turns a project into steps. [`Run`] runs them on some [`Devices`].

#[cfg(test)]
mod ask_tests;
mod compile;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures;
#[cfg(test)]
mod function_tests;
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
pub use project::{Block, Field, Function, Input, Project, Tune, Variable};
pub use run::{Call, Doing, Inside, Next, Question, Run, Stack};
pub use value::Value;
pub use world::{Act, Devices, Reading, Report};
