//! Zonk's blocks in the two forms people meet them in: as the editor draws them, and written as
//! text, the way the guides and lessons write them. Nothing here serves a page.
//!
//! [`editor_blocks`] gives every block and drawer in the form Blockly reads. [`Samples`] reads
//! blocks written as text with those blocks' own words, and gives the project Blockly would
//! save.

mod editor;
mod samples;

pub use editor::editor_blocks;
pub use samples::{Problem, Samples, Unreadable};
