//! Dates and times, with a note of whether they can be trusted.

use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

/// Present once the system has set its clock from the network.
const CLOCK_SET: &str = "/run/systemd/timesync/synchronized";

/// When something happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub struct Stamp {
    /// Seconds since 1970.
    pub time: u64,
    /// Whether the clock was known to be right. The Pi 4 has no clock battery.
    pub sure: bool,
}

impl Stamp {
    /// The time now.
    #[must_use]
    pub fn now() -> Self {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        Self {
            time: since.map_or(0, |since| since.as_secs()),
            sure: Path::new(CLOCK_SET).exists(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_is_after_this_was_written() {
        assert!(Stamp::now().time > 1_780_000_000);
    }
}
