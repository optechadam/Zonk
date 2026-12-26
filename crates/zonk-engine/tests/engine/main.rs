//! Runs projects through the engine's public API, on pretend devices with a pretend clock.
#![expect(
    clippy::unwrap_used,
    reason = "these are test helpers, and a test that can't go on should stop"
)]

mod apart;
mod asking;
mod blocks;
mod breakpoints;
mod console;
mod for_loop;
mod functions;
mod if_chain;
mod language;
mod limits;
mod lists;
mod loops;
mod messages;
mod sensors;
mod slow_motion;
mod sound;
mod stepping;
mod switch;
mod timing;
