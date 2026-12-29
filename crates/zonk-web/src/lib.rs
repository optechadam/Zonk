//! Serves the block editor, and carries out what it asks for.

mod answer;
mod api;
mod class_code;
mod error;
mod files;
mod guard;
mod lessons;
mod live;
mod pathways;
mod server;
mod site;
#[cfg(test)]
mod stored;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod testing;

pub use class_code::{Access, Code};
pub use error::WebError;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use server::{router, serve};
pub use site::{Setup, Site};
// A `Setup` brings pathways as these.
pub use zonk_pathways::PathwayFiles;
