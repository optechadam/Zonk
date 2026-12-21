//! Remembers how Zonk ended, so that a project that brings it down can't do so again and again.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use zonk_errors::ZonkError;
use zonk_util::files::{Readers, write_whole};

const FILE: &str = "starts.json";
/// Two bad ends this close together, in seconds, mean that starting projects is what does it.
const CLOSE_TOGETHER: f64 = 60.0;
const TOO_MANY: usize = 2;

/// A moment on this computer. It counts from when the Pi turned on, because the Pi has no clock
/// battery and its date can jump.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    /// Different each time the Pi turns on.
    pub boot: String,
    /// Seconds since then.
    pub seconds: f64,
}

impl Moment {
    /// This moment.
    pub fn now() -> Self {
        let read = |file: &str| fs::read_to_string(file).unwrap_or_default();
        let uptime = read("/proc/uptime");
        let seconds = uptime.split(' ').next().and_then(|text| text.parse().ok());
        Self {
            boot: read("/proc/sys/kernel/random/boot_id").trim().to_owned(),
            seconds: seconds.unwrap_or_default(),
        }
    }
}

/// What is kept on disk.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    boot: String,
    running: bool,
    /// When Zonk was found to have ended badly, in seconds since the Pi turned on.
    bad_ends: Vec<f64>,
}

/// This start of Zonk.
#[derive(Debug)]
pub struct Start {
    file: PathBuf,
    record: Record,
}

impl Start {
    /// Notes that Zonk has started. If it was still running according to the last note, it ended
    /// badly. Unplugging the Pi doesn't count, because kids do that all the time.
    pub fn begin(folder: &Path, now: &Moment) -> Self {
        let file = folder.join(FILE);
        let before = fs::read_to_string(&file).ok();
        let before = before.and_then(|text| serde_json::from_str::<Record>(&text).ok());
        let mut record = before
            .filter(|record| record.boot == now.boot)
            .unwrap_or_default();
        if record.running {
            record.bad_ends.push(now.seconds);
        }
        record
            .bad_ends
            .retain(|end| now.seconds - end < CLOSE_TOGETHER);
        record.boot.clone_from(&now.boot);
        record.running = true;
        let start = Self { file, record };
        start.keep();
        start
    }

    /// Whether it is safe to start projects.
    pub const fn may_start_projects(&self) -> bool {
        self.record.bad_ends.len() < TOO_MANY
    }

    /// Notes that Zonk ended as it should, with everything turned off.
    pub fn ended_well(mut self) {
        self.record.running = false;
        self.keep();
    }

    fn keep(&self) {
        let text = serde_json::to_vec(&self.record).map_err(|error| ZonkError::StorageFailed {
            detail: error.to_string(),
        });
        let kept = text.and_then(|text| {
            write_whole(&self.file, &text, Readers::Owner).map_err(|error| {
                ZonkError::StorageFailed {
                    detail: error.to_string(),
                }
            })
        });
        if let Err(error) = kept {
            tracing::warn!(%error, "this start wasn't noted");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(boot: &str, seconds: f64) -> Moment {
        Moment {
            boot: boot.into(),
            seconds,
        }
    }

    #[test]
    fn two_bad_ends_within_a_minute_keep_projects_from_starting() {
        let folder = tempfile::tempdir().unwrap();
        let start = |seconds| Start::begin(folder.path(), &at("a", seconds)).may_start_projects();
        assert!(start(10.0));
        assert!(start(12.0));
        assert!(!start(14.0));
        // It stays that way while it keeps happening, and ends once it has gone well for a while.
        assert!(!start(30.0));
        assert!(start(95.0));
    }

    #[test]
    fn bad_ends_far_apart_or_after_a_good_one_are_forgiven() {
        let folder = tempfile::tempdir().unwrap();
        let start = |seconds| Start::begin(folder.path(), &at("a", seconds));
        start(10.0);
        assert!(start(3600.0).may_start_projects());
        assert!(start(3700.0).may_start_projects());
        for seconds in [3701.0, 3702.0, 3703.0] {
            let start = start(seconds);
            assert_eq!(start.record.bad_ends.len(), 2);
            start.ended_well();
        }
        assert!(start(3800.0).may_start_projects());
    }

    #[test]
    fn unplugging_the_pi_is_not_a_bad_end() {
        let folder = tempfile::tempdir().unwrap();
        for boot in ["a", "b", "c", "d"] {
            let start = Start::begin(folder.path(), &at(boot, 10.0));
            assert!(start.may_start_projects() && start.record.bad_ends.is_empty());
        }
    }

    #[test]
    fn a_damaged_or_missing_note_lets_projects_start() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "{").unwrap();
        assert!(Start::begin(folder.path(), &at("a", 1.0)).may_start_projects());
        let nowhere = Start::begin(Path::new("/nowhere"), &at("a", 1.0));
        assert!(nowhere.may_start_projects());
        nowhere.ended_well();
    }

    #[test]
    fn this_computer_knows_the_moment() {
        let (first, second) = (Moment::now(), Moment::now());
        assert!(!first.boot.is_empty() && first.boot == second.boot);
        assert!(first.seconds > 0.0 && second.seconds >= first.seconds);
    }
}
