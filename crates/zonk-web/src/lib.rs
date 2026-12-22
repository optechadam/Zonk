//! Serves the block editor, and carries out what it asks for.

mod answer;
mod api;
mod app;
mod blocks;
mod class_code;
mod error;
mod files;
mod guard;
mod lessons;
mod live;
mod recorder;
mod samples;
mod server;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod testing;

pub use app::{App, Setup};
pub use class_code::Access;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::CHOSEN_NAMES;
pub use error::WebError;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use recorder::{Recorder, record};
pub use server::{router, serve};

#[cfg(test)]
mod tests;
