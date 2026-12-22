//! Waits and time: when blocks run, and when a project is finished.

use std::time::Duration;

use zonk_engine::{
    Next,
    fixtures::repeat,
    testing::{Bench, block, when_started},
};

use crate::blocks::{light, wait};

#[test]
fn a_light_stays_on_until_stop() {
    let mut bench = Bench::new(&[when_started(&[light("on")])]);
    assert_eq!(bench.until(1_000), Next::KeepingOn);
    bench.run.stop(&mut bench.devices).unwrap();
    assert_eq!(bench.devices.told, ["0 D16 on", "0 all safe"]);
    assert_eq!(
        bench
            .run
            .advance(Duration::from_secs(2), &mut bench.devices),
        Next::Finished
    );
}

#[test]
fn a_project_with_everything_off_is_finished() {
    let mut bench = Bench::new(&[when_started(&[light("on"), wait(0.5), light("off")])]);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.devices.told, ["0 D16 on", "500 D16 off"]);
}

#[test]
fn waits_follow_each_other_exactly_even_when_the_pi_is_late() {
    let mut bench = Bench::new(&[when_started(&[repeat(3.0, &[light("on"), wait(0.1)])])]);
    for now in [0, 130, 245, 300] {
        bench.devices.now = Duration::from_millis(now);
        bench.run.advance(bench.devices.now, &mut bench.devices);
    }
    // Due at 100 and 200. The second was 45 ms late, so the last is still due at 300.
    assert_eq!(bench.devices.told, ["0 D16 on", "130 D16 on", "245 D16 on"]);
    assert_eq!(
        bench
            .run
            .advance(Duration::from_millis(300), &mut bench.devices),
        Next::KeepingOn
    );
}

#[test]
fn a_script_that_is_very_late_counts_from_now() {
    let mut bench = Bench::new(&[when_started(&[wait(0.1), wait(0.1), light("on")])]);
    let mut at = |now| {
        bench
            .run
            .advance(Duration::from_millis(now), &mut bench.devices)
    };
    assert_eq!(at(0), Next::At(Duration::from_millis(100)));
    assert_eq!(at(151), Next::At(Duration::from_millis(251)));
}

#[test]
fn busy_blocks_are_the_ones_that_ran_and_the_ones_being_waited_on() {
    let quick = block("zonk_reset_timer", "quick", "", "");
    let later = block("zonk_reset_timer", "later", "", "");
    let mut bench = Bench::new(&[when_started(&[quick, wait(0.1), later])]);
    assert!(bench.run.busy_blocks().is_empty());
    bench.until(0);
    let busy = bench.run.busy_blocks();
    assert!(busy.contains("quick") && busy.contains("wait") && !busy.contains("later"));
    bench.until(50);
    assert_eq!(Vec::from_iter(bench.run.busy_blocks()), ["wait"]);
    bench.until(200);
    assert!(bench.run.busy_blocks().contains("later"));
    assert!(bench.run.busy_blocks().is_empty());
}

#[test]
fn a_negative_wait_is_no_wait() {
    let mut bench = Bench::new(&[when_started(&[wait(-5.0), light("on")])]);
    bench.until(0);
    assert_eq!(bench.devices.told, ["0 D16 on"]);
}
