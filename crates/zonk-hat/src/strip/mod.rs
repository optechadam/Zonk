//! Strips of colored LEDs, such as a ring or a stick, lit by a helper of their own.
//!
//! The LEDs take each bit as a pulse timed to a fraction of a microsecond. On a Pi 4 only the PWM
//! fed by DMA can send that, and it needs the Pi's memory directly. So the Zonk service, which
//! serves the editor and runs projects, never drives them: a small helper does, as its own
//! service, and Zonk sends it the colors over a Unix socket.

mod client;
mod helper;
mod message;
mod pi;
mod pwm_dma;
mod saved;
mod signal;

pub(crate) use client::HelperStrip;
#[cfg(test)]
pub(crate) use helper::tests;
pub use helper::{Helper, Lights};
pub use pwm_dma::PwmDma;

impl PwmDma {
    /// Lights a strip on this Pi's PWM socket.
    #[must_use]
    pub fn on_this_pi() -> Self {
        Self::new(pi::ThisPi, KEPT)
    }
}

/// Where the helper listens. Only the `zonk` group can reach it.
pub const SOCKET: &str = "/run/zonk-strip/socket";

/// Where the helper keeps what Linux had set for the PWM while a strip has it. The folder is kept
/// when the helper restarts, and is gone when the Pi does, as the registers are fresh then too.
const KEPT: &str = "/run/zonk-strip/linux-pwm";

#[cfg(test)]
mod pi_tests {
    use super::*;

    #[test]
    fn the_strip_on_this_pi_takes_nothing_until_it_is_sent_colors() {
        assert_eq!(
            format!("{:?}", PwmDma::on_this_pi()),
            "PwmDma { taken: false, .. }"
        );
    }
}
