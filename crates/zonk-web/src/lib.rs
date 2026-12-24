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
mod pathways;
mod samples;
mod server;
#[cfg(test)]
mod stored;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod testing;
mod vault;

pub use app::{App, Setup};
pub use class_code::Access;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::CHOSEN_NAMES;
pub use error::WebError;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use lessons::Lesson;
pub use pathways::{Note, Pathway, PathwayFault, PathwayFiles, Tab, picture_type, read_pathway};
pub use server::{router, serve};
pub use vault::{check_pathway, pathway_id, read_pathway_at, read_pathways_in};
