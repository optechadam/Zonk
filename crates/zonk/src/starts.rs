//! Remembers how Zonk ended, so that a project that brings it down can't do so again and again.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use zonk_store::StoreError;
use zonk_util::files::{Readers, write_whole};

const FILE: &str = "starts.json";
/// Two bad ends this close together, in seconds, mean that starting projects is what does it.
const CLOSE_TOGETHER: f64 = 60.0;
const TOO_MANY: usize = 2;
/// So do three within this long, in seconds, for a project that brings Zonk down more slowly.
/// One crash now and then is still forgiven.
const LONG_WHILE: f64 = 30.0 * 60.0;
const TOO_MANY_IN_A_LONG_WHILE: usize = 3;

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
    /// When this start was, in seconds since the Pi turned on.
    now: f64,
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
        record.bad_ends.retain(|end| now.seconds - end < LONG_WHILE);
        record.boot.clone_from(&now.boot);
        record.running = true;
        let start = Self {
            file,
            record,
            now: now.seconds,
        };
        start.keep();
        start
    }

    /// Whether it is safe to start projects: not after two bad ends within a minute, nor after
    /// three within half an hour.
    pub fn may_start_projects(&self) -> bool {
        let bad_ends = &self.record.bad_ends;
        let close = bad_ends
            .iter()
            .filter(|end| self.now - **end < CLOSE_TOGETHER);
        close.count() < TOO_MANY && bad_ends.len() < TOO_MANY_IN_A_LONG_WHILE
    }

    /// Notes that Zonk ended as it should, with everything turned off.
    pub fn ended_well(mut self) {
        self.record.running = false;
        self.keep();
    }

    fn keep(&self) {
        let text = serde_json::to_vec(&self.record).map_err(io::Error::from);
        let kept = text.and_then(|text| write_whole(&self.file, &text, Readers::Owner));
        if let Err(cause) = kept {
            let error = StoreError::failed(self.file.display(), cause);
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
        // It stays that way while it keeps happening. Four bad ends are more than the slow rule
        // forgives too, so it ends only once half an hour has gone by with none.
        assert!(!start(30.0));
        assert!(!start(95.0));
        assert!(start(95.0 + LONG_WHILE));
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
            // The bad ends at 3600, 3700 and 3701: a good end in between adds none.
            assert_eq!(start.record.bad_ends.len(), 3);
            start.ended_well();
        }
        // Half an hour after the last bad end, projects start again.
        assert!(!start(3800.0).may_start_projects());
        assert!(start(3701.0 + LONG_WHILE).may_start_projects());
    }

    #[test]
    fn bad_ends_a_few_minutes_apart_keep_projects_from_starting_at_the_third() {
        let folder = tempfile::tempdir().unwrap();
        let start = |seconds| Start::begin(folder.path(), &at("a", seconds)).may_start_projects();
        assert!(start(10.0));
        assert!(start(110.0));
        assert!(start(210.0));
        assert!(!start(310.0));
        // A new start of the Pi forgets all of it.
        assert!(Start::begin(folder.path(), &at("b", 320.0)).may_start_projects());
    }

    #[test]
    fn two_bad_ends_far_apart_with_no_third_let_projects_start() {
        let folder = tempfile::tempdir().unwrap();
        let start = |seconds| Start::begin(folder.path(), &at("a", seconds)).may_start_projects();
        assert!(start(10.0));
        assert!(start(500.0));
        assert!(start(1000.0));
        // The first bad end, at 500, has aged out by the next.
        assert!(start(500.0 + LONG_WHILE + 1.0));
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

    /// A number of seconds that `zonk.service` sets.
    fn service_setting(name: &str) -> f64 {
        let unit = include_str!("../../../packaging/zonk.service");
        let value = unit
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='));
        value.unwrap().parse().unwrap()
    }

    /// How long systemd waits before its `restart`th restart since the last start by hand,
    /// counting from 1: `RestartSec` at first, growing in `RestartSteps` even steps to
    /// `RestartMaxDelaySec`.
    fn restart_delay(restart: u16) -> f64 {
        let first = service_setting("RestartSec");
        let most = service_setting("RestartMaxDelaySec");
        let steps = service_setting("RestartSteps");
        let step = f64::from(restart - 1);
        if step >= steps {
            most
        } else {
            first * (most / first).powf(step / steps)
        }
    }

    #[test]
    fn the_restarts_wait_longer_each_time_up_to_half_a_minute() {
        let about = |delay: f64, seconds: f64| (delay - seconds).abs() < 0.01;
        let delays: Vec<f64> = (1..=12).map(restart_delay).collect();
        assert!(about(delays[0], 1.0) && delays[1] < 2.0, "{delays:?}");
        assert!(delays[..11].windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            about(delays[10], 30.0) && about(delays[11], 30.0),
            "{delays:?}"
        );
    }

    /// Zonk notes a bad end when it starts again, so systemd's waits between restarts count
    /// towards the time between bad ends. With the waits the service sets, a project that brings
    /// Zonk down is held back as soon as it was with a wait of 1 second, and at most one start
    /// later once the waits have grown to their longest.
    #[test]
    fn slower_restarts_still_hold_back_a_project_that_keeps_ending_zonk() {
        // Restarts by systemd since the Pi started: none, or so many that each wait is the
        // longest.
        for restarts_before in [0, 100] {
            for ends_after in [1.0, 25.0, 40.0, 55.0, 850.0] {
                let folder = tempfile::tempdir().unwrap();
                let mut now = 10.0;
                let mut restart = restarts_before;
                let mut starts = 1;
                while Start::begin(folder.path(), &at("a", now)).may_start_projects() {
                    assert!(starts < 10, "{ends_after} seconds never held it back");
                    restart += 1;
                    now += ends_after + restart_delay(restart);
                    starts += 1;
                }
                // As with a wait of 1 second: the third start, unless the bad ends are more
                // than a minute apart.
                let held_at = if restarts_before == 0 && ends_after <= 55.0
                    || restarts_before > 0 && ends_after <= 25.0
                {
                    3
                } else {
                    4
                };
                assert_eq!(starts, held_at, "{restarts_before} {ends_after}");
            }
        }
    }

    #[test]
    fn this_computer_knows_the_moment() {
        let (first, second) = (Moment::now(), Moment::now());
        assert!(!first.boot.is_empty() && first.boot == second.boot);
        assert!(first.seconds > 0.0 && second.seconds >= first.seconds);
    }
}
