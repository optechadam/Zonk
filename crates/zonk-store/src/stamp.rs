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
        Self::at(SystemTime::now())
    }

    /// A time the system clock said, such as when something happened that is written down only
    /// now. It is sure if the clock is known to be right now.
    #[must_use]
    pub fn at(time: SystemTime) -> Self {
        Self::from_clock(time, Path::new(CLOCK_SET))
    }

    /// The time a clock says, sure if the file the system makes once the clock is set is there.
    /// A time before 1970 is 0.
    fn from_clock(time: SystemTime, set_mark: &Path) -> Self {
        let since = time.duration_since(UNIX_EPOCH);
        Self {
            time: since.map_or(0, |since| since.as_secs()),
            sure: set_mark.exists(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::time::Duration;

    #[test]
    fn now_is_after_this_was_written() {
        assert!(Stamp::now().time > 1_780_000_000);
    }

    #[test]
    fn a_clock_is_sure_once_the_system_has_set_it() {
        let folder = tempfile::tempdir().unwrap();
        let mark = folder.path().join("synchronized");
        let time = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let unsure = Stamp::from_clock(time, &mark);
        assert_eq!(
            unsure,
            Stamp {
                time: 1_800_000_000,
                sure: false
            }
        );
        std::fs::write(&mark, "").unwrap();
        assert!(Stamp::from_clock(time, &mark).sure);
    }

    #[test]
    fn a_time_from_before_keeps_its_seconds() {
        let earlier = UNIX_EPOCH + Duration::from_millis(1_800_000_000_900);
        assert_eq!(Stamp::at(earlier).time, 1_800_000_000);
        assert_eq!(Stamp::at(earlier).sure, Stamp::now().sure);
    }

    #[test]
    fn a_clock_before_1970_says_0() {
        let before = UNIX_EPOCH - Duration::from_secs(5);
        assert_eq!(
            Stamp::from_clock(before, Path::new("/no/such/mark")).time,
            0
        );
    }
}
