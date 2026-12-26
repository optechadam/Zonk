//! Checks a build of Zonk on a real Pi from another computer.
//!
//! Everything the editor does is a plain request to the Pi, so this program does what a person
//! at the editor would: it logs in, makes a project for each check, runs it, follows the live
//! connection, and compares what Zonk printed and showed with what the check wants. Only then
//! does it ask a person what the part did. It always stops what it started and removes the
//! projects it made, and never touches any other.
//!
//! It is kept apart from the program that runs on the Pi: `zonk` doesn't depend on it, and it
//! isn't in the Pi's package. It has no hardware code, so it runs on Windows, macOS and Linux.
//!
//! - [`check`] reads checks from folders.
//! - [`pi`] talks to the Pi.
//! - [`watch`] gathers what a run showed and compares it. No I/O.
//! - [`person`] asks the person at the Pi, through any reader and writer.
//! - [`report`] is what was found, as a value and as lines.
//! - [`run`](mod@run) does each check and cleans up.
//! - [`command`] reads what was typed and is the whole program but for the real terminal.

pub mod check;
pub mod command;
mod error;
pub mod person;
pub mod pi;
pub mod report;
pub mod run;
pub mod watch;
pub mod words;

pub use error::PiTestError;
