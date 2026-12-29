//! Asks the real server for things, as a page would. Only the board is pretend.
#![expect(
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "these are test helpers, and a test that can't go on should stop"
)]

mod access;
mod addresses;
mod bench;
mod debugging;
mod live;
mod logs;
mod new_part;
mod pages;
mod pathways;
mod projects;
mod running;
mod slot_names;
mod starting;
