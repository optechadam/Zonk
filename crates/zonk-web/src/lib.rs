//! Serves the block editor, and carries out what it asks for.

mod answer;
mod api;
mod check;
mod class_code;
mod error;
mod files;
mod guard;
mod lessons;
mod live;
mod markdown;
mod pathways;
mod server;
mod site;
#[cfg(test)]
mod stored;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod testing;
mod vault;

pub use check::{CheckWords, check_typed};
pub use class_code::{Access, Code};
pub use error::WebError;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use lessons::Lesson;
pub use pathways::{Note, Pathway, PathwayFault, PathwayFiles, Tab, picture_type, read_pathway};
pub use server::{router, serve};
pub use site::{Setup, Site};
pub use vault::{check_pathway, pathway_id, read_pathway_at, read_pathways_in};
