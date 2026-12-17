//! Reads the projects that the block editor saves, and works out what their blocks mean.

mod project;
mod value;

pub use project::{Block, Field, Project, Variable};
pub use value::Value;
