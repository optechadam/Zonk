//! Slow motion, and problems while stepping.

use std::time::Duration;

use zonk_engine::{
    Doing, Next,
    fixtures::{change, log, log_value},
    testing::{Bench, block, number, slot, when_started},
};

use crate::blocks::{blocks_in_order, breakpoints, light, named, slow, stepping, wait, with_count};

#[test]
fn slow_motion_waits_before_each_block_and_shows_the_block_it_waits_to_do() {
    let mut bench = Bench::new(&[when_started(&[light("on"), log("hi"), light("off")])]);
    slow(&mut bench, 0.5);
    bench.until(499);
    assert!(
        bench.devices.told.is_empty(),
        "it waits before the first block"
    );
    let inside = bench.run.inside();
    assert_eq!(inside.slow, Some(Duration::from_millis(500)));
    assert_eq!(inside.stacks[0].doing, Doing::Running);
    assert_eq!(inside.stacks[0].block.as_deref(), Some("light"));
    assert_eq!(bench.run.busy_blocks(), ["light".to_owned()].into());
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.devices.told, ["500 D16 on", "1500 D16 off"]);
    assert_eq!(bench.lines(), ["hi"]);
}

#[test]
fn slow_motion_keeps_waits_whole_and_a_loop_waits_on_every_round() {
    let inputs = format!("{},{}", number("TIMES", 2.0), slot("DO", &light("on")));
    let twice = named("zonk_repeat", "loop", &inputs);
    let mut bench = Bench::new(&[when_started(&[wait(1.0), twice])]);
    slow(&mut bench, 0.25);
    assert_eq!(bench.until(60_000), Next::KeepingOn);
    // 0.25 before the wait, 1 for the wait, 0.25 before the loop, then 0.25 before the light
    // and before the loop's next round, each time.
    assert_eq!(bench.devices.told, ["1750 D16 on", "2250 D16 on"]);
}

#[test]
fn slow_motion_can_change_while_it_runs_and_has_limits() {
    let mut bench = Bench::new(&[when_started(&[light("on"), light("off")])]);
    slow(&mut bench, 10.0);
    assert_eq!(bench.run.inside().slow, Some(Duration::from_secs(2)));
    slow(&mut bench, 0.01);
    assert_eq!(bench.run.inside().slow, Some(Duration::from_millis(100)));
    slow(&mut bench, 2.0);
    bench.until(1_000);
    // Turned off part way through a wait before a block, it goes on at once.
    bench.run.set_slow(None);
    bench.wake_at(1_000);
    assert_eq!(bench.run.inside().slow, None);
    bench.until(60_000);
    assert_eq!(bench.devices.told, ["1000 D16 on", "1000 D16 off"]);
}

#[test]
fn breakpoints_pause_slow_motion_and_step_does_not_wait() {
    let mut bench = Bench::new(&[when_started(&[light("on"), log("hi"), light("off")])]);
    slow(&mut bench, 0.5);
    bench.run.set_breakpoints(breakpoints(&["log"]));
    assert_eq!(bench.until(60_000), Next::Paused);
    assert_eq!(bench.devices.told, ["500 D16 on"]);
    assert_eq!(bench.run.next_block().as_deref(), Some("log"));
    // It paused after its wait before the block, so the block runs as soon as it goes on.
    bench.run.step();
    assert_eq!(bench.until(60_000), Next::Paused);
    assert_eq!(bench.lines(), ["hi"]);
    bench.run.step();
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.devices.told[1], "1000 D16 off", "Step doesn't wait");
}

#[test]
fn slow_motion_waits_once_before_a_wait_until_not_at_every_look() {
    let count = block("variables_get", "count", r#""VAR":{"id":"c"}"#, "");
    let inputs = format!("{},{}", slot("A", &count), number("B", 0.0));
    let more = block("zonk_compare", "more", r#""OP":"more""#, &inputs);
    let until = named("zonk_wait_until", "until", &slot("CONDITION", &more));
    let mut bench = with_count(&[
        when_started(&[until, light("on")]),
        when_started(&[wait(1.0), change("c", 1.0)]),
    ]);
    slow(&mut bench, 2.0);
    // The count changes at 5 s: 2 before the wait, 1 for it, 2 before the change. Looking
    // again at every tick, the first stack sees it then, and waits 2 before the light.
    bench.until(60_000);
    let on = bench.devices.told[0].split(' ').next().unwrap();
    let on: u64 = on.parse().unwrap();
    assert!((7_000..7_100).contains(&on), "{on}");
}

#[test]
fn a_problem_while_stepping_stops_only_its_stack() {
    let inputs = format!("{},{}", number("A", 1.0), number("B", 0.0));
    let sum = block("zonk_math", "sum", r#""OP":"divide""#, &inputs);
    let mut bench = stepping(&[
        when_started(&[log_value(&sum), log("never")]),
        when_started(&[light("on")]),
    ]);
    assert_eq!(blocks_in_order(&mut bench, 9), ["log", "light"]);
    assert_eq!(bench.problems(), ["0 sum divided_by_zero"]);
    bench.run.stop(&mut bench.devices).unwrap();
    assert_eq!(bench.run.next_block(), None);
}
