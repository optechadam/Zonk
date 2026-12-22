//! Messages between stacks, and the stop block.

use std::time::Duration;

use zonk_engine::{
    Next, Report,
    fixtures::{change, log, log_value, variable},
    testing::{Bench, when_started},
};

use crate::blocks::{around, broadcast, broadcast_wait, light, note, stop, wait, when_received};

#[test]
fn a_message_restarts_a_script_that_is_running() {
    let mut bench = Bench::new(&[
        when_started(&[broadcast("go"), wait(0.2), broadcast("go")]),
        when_received("go", &[log("top"), wait(0.3), log("end")]),
    ]);
    bench.until(2_000);
    assert_eq!(bench.lines(), ["top", "top", "end"]);
    assert_eq!(bench.reports.last().unwrap().0, 500);
}

#[test]
fn broadcast_and_wait_waits_for_every_script() {
    let mut bench = Bench::new(&[
        when_started(&[broadcast_wait("go"), log("done")]),
        when_received("go", &[wait(0.1)]),
        when_received("go", &[wait(0.3)]),
    ]);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.reports, [(300, Report::Wrote("done".into()))]);
}

#[test]
fn broadcast_and_wait_ends_if_the_script_is_restarted_or_missing() {
    let mut bench = Bench::new(&[
        when_started(&[broadcast_wait("go"), log("let go")]),
        when_started(&[wait(0.1), broadcast("go")]),
        when_received("go", &[wait(5.0)]),
        when_started(&[broadcast_wait("nobody"), log("no one")]),
    ]);
    bench.until(1_000);
    assert_eq!(bench.lines(), ["no one", "let go"]);
    assert_eq!(bench.reports[1].0, 100);
}

#[test]
fn songs_stay_in_time_across_broadcast_and_wait() {
    let mut bench = Bench::new(&[
        when_started(&[broadcast_wait("verse"), note("C5", 0.5)]),
        when_received("verse", &[note("A4", 0.5)]),
    ]);
    for now in [0, 475, 520, 1_000] {
        bench.devices.now = Duration::from_millis(now);
        bench.run.advance(bench.devices.now, &mut bench.devices);
    }
    // The second note began 20 ms late but still ends on the beat, after its short silence.
    assert_eq!(
        bench.devices.told,
        ["0 D5 440", "475 D5 quiet", "520 D5 523", "1000 D5 quiet"]
    );
}

#[test]
fn a_script_that_messages_itself_starts_once_each_tick() {
    for send in [broadcast("go"), broadcast_wait("go")] {
        let mut bench = Bench::new(&[
            when_started(&[broadcast("go")]),
            when_received("go", &[change("n", 1.0), send, log("never")]),
            when_started(&[wait(1.0), log_value(&variable("n"))]),
        ]);
        bench.until(1_000);
        assert_eq!(bench.lines(), ["100"]);
    }
}

#[test]
fn stop_this_others_and_all() {
    let mut bench = Bench::new(&[when_started(&[log("a"), stop("this"), log("never")])]);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.lines(), ["a"]);

    let mut bench = Bench::new(&[
        when_started(&[wait(0.1), stop("others"), log("me")]),
        when_started(&[note("A4", 5.0), log("never")]),
    ]);
    assert_eq!(bench.until(10_000), Next::Finished);
    assert_eq!(bench.devices.told, ["0 D5 440", "100 D5 quiet"]);
    assert_eq!(bench.lines(), ["me"]);

    let mut bench = Bench::new(&[
        when_started(&[light("on"), wait(0.1), stop("all"), log("never")]),
        when_started(&[around("zonk_forever", &[wait(1.0)])]),
    ]);
    assert_eq!(bench.until(10_000), Next::Finished);
    assert_eq!(bench.lines(), Vec::<&str>::new());
}
