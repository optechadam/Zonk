//! Reads teachers' pathways, from a folder or a zip of notes, pictures and starter projects,
//! checks them and turns their markdown into lessons. Nothing here needs a Pi or a web server,
//! so the Pi, the checker on a teacher's own computer and a class server can all read a pathway
//! the same way.

mod check;
mod error;
mod lessons;
pub mod markdown;
mod pathway;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod testing;
mod vault;

pub use check::{CheckWords, check_typed};
pub use error::PathwayError;
#[cfg(any(test, feature = "test-fixtures"))]
pub use error::every_error;
pub use lessons::{Lesson, samples_of, slug};
pub use pathway::{
    Note, Pathway, PathwayFault, PathwayFiles, Tab, is_project, picture_type, read_pathway,
    read_with_samples, sort_pathways, starter_blocks,
};
pub use vault::{check_pathway, pathway_id, read_pathway_at, read_pathways_in};
