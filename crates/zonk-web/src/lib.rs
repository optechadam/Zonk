//! Serves the block editor, and carries out what it asks for.

mod answer;
mod api;
mod app;
mod blocks;
mod class_code;
mod files;
mod guard;
mod lessons;
mod live;
mod recorder;
mod samples;
mod server;

pub use app::{App, Setup};
pub use class_code::{Access, write_private};
pub use recorder::{Recorder, record};
pub use server::{router, serve};

#[cfg(test)]
mod tests;
