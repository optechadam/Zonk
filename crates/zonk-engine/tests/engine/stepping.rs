//! Pause, Step and Continue.

use std::time::Duration;

use zonk_engine::{
    Next, Reading,
    fixtures::{log, log_value},
    testing::{Bench, block, number, slot, when_started},
};

use crate::blocks::{
    blocks_in_order, broadcast_wait, light, named, note, stepping, wait, when_pressed,
    when_received,
};

#[test]
fn step_by_step_one_block_runs_at_a_time() {
    let mut bench = stepping(&[when_started(&[light("on"), log("hi"), light("off")])]);
    assert_eq!(bench.until(0), Next::Paused);
    assert!(bench.run.is_stepping());
    assert_eq!(bench.run.next_block().as_deref(), Some("light"));
    assert!(bench.devices.told.is_empty());
    // Being asked again changes nothing. Only a step does.
    assert_eq!(bench.until(0), Next::Paused);
    bench.run.step();
    assert_eq!(bench.until(0), Next::Paused);
    assert_eq!(bench.devices.told, ["0 D16 on"]);
    assert_eq!(bench.run.next_block().as_deref(), Some("log"));
    assert!(bench.lines().is_empty());
    // The block that is done was busy. The one that comes next isn't yet.
    assert_eq!(bench.run.busy_blocks(), ["light".to_owned()].into());
    assert!(bench.run.busy_blocks().is_empty());
    bench.run.step();
    assert_eq!(bench.until(0), Next::Paused);
    assert_eq!(bench.lines(), ["hi"]);
    bench.run.step();
    assert_eq!(bench.until(0), Next::Finished);
    assert_eq!(bench.run.next_block(), None);
}

#[test]
fn a_step_does_a_whole_wait_and_time_stands_still_between_steps() {
    let reset = named("zonk_reset_timer", "reset", "");
    let timer = named("zonk_timer", "time", "");
    let blocks = [reset, wait(1.0), log_value(&timer), note("A4", 0.5)];
    let mut bench = stepping(&[when_started(&blocks)]);
    bench.until(0);
    bench.run.step();
    assert_eq!(bench.until(5_000), Next::Paused);
    bench.run.busy_blocks();
    bench.run.step();
    // While the block goes on, time does too, and nothing else is next.
    assert_eq!(bench.until(500), Next::At(Duration::from_secs(1)));
    assert_eq!(bench.run.next_block(), None);
    assert_eq!(
        bench.run.busy_blocks(),
        ["n", "wait"].map(String::from).into()
    );
    assert_eq!(bench.run.busy_blocks(), ["wait".to_owned()].into());
    // A press too early does nothing.
    bench.run.step();
    assert_eq!(bench.until(60_000), Next::Paused);
    assert_eq!(bench.run.next_block().as_deref(), Some("log"));
    bench.run.step();
    assert_eq!(bench.until(60_000), Next::Paused);
    assert_eq!(bench.lines(), ["1"]);
    bench.run.step();
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.devices.told, ["1000 D5 440", "1475 D5 quiet"]);
}

#[test]
fn loops_are_next_once_before_each_pass() {
    let again = |kind: &str, inputs: &str| {
        let inputs = format!("{inputs}{}", slot("DO", &log("x")));
        named(kind, "loop", &inputs)
    };
    let twice = again("zonk_repeat", &format!("{},", number("TIMES", 2.0)));
    let mut bench = stepping(&[when_started(&[twice])]);
    assert_eq!(
        blocks_in_order(&mut bench, 9),
        ["loop", "log", "loop", "log", "loop"]
    );
    assert_eq!(bench.lines(), ["x", "x"]);

    let mut bench = stepping(&[when_started(&[again("zonk_forever", "")])]);
    assert_eq!(
        blocks_in_order(&mut bench, 5),
        ["loop", "log", "loop", "log", "loop"]
    );

    let until = block(
        "zonk_repeat_while_until",
        "loop",
        r#""MODE":"until""#,
        &slot("DO", &log("x")),
    );
    let mut bench = stepping(&[when_started(&[until])]);
    assert_eq!(
        blocks_in_order(&mut bench, 4),
        ["loop", "log", "loop", "log"]
    );

    // Even an empty one, which would never get anywhere.
    let mut bench = stepping(&[when_started(&[named("zonk_forever", "loop", "")])]);
    assert_eq!(blocks_in_order(&mut bench, 3), ["loop", "loop", "loop"]);
}

#[test]
fn only_the_blocks_that_run_are_stepped_through() {
    let inputs = format!("{},{}", slot("DO", &log("yes")), slot("ELSE", &light("on")));
    let choice = named("zonk_if", "choice", &inputs);
    let mut bench = stepping(&[when_started(&[choice])]);
    assert_eq!(blocks_in_order(&mut bench, 9), ["choice", "light"]);
}

#[test]
fn stacks_take_turns_as_they_do_without_pausing() {
    let mut bench = stepping(&[
        when_started(&[log("a1"), log("a2"), wait(5.0), log("a3")]),
        when_started(&[log("b1"), log("b2")]),
    ]);
    let mut said = Vec::new();
    for _ in 0..3 {
        assert_eq!(bench.until(0), Next::Paused);
        said.push(bench.run.next_block().unwrap());
        bench.run.step();
    }
    assert_eq!(said, ["log", "log", "wait"]);
    // While the first stack waits, the other one can be stepped through.
    bench.until(1_000);
    assert_eq!(bench.run.next_block().as_deref(), Some("log"));
    bench.step_at(1_000);
    bench.until(1_000);
    bench.step_at(2_000);
    assert_eq!(bench.until(2_000), Next::At(Duration::from_secs(5)));
    assert_eq!(bench.lines(), ["a1", "a2", "b1", "b2"]);
    assert_eq!(bench.until(60_000), Next::Paused);
    bench.run.step();
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.lines().last(), Some(&"a3"));
}

#[test]
fn broadcast_and_wait_is_done_when_the_other_stack_is() {
    let mut bench = stepping(&[
        when_started(&[broadcast_wait("go"), log("after")]),
        when_received("go", &[log("during")]),
    ]);
    assert_eq!(blocks_in_order(&mut bench, 9), ["send", "log", "log"]);
    assert_eq!(bench.lines(), ["during", "after"]);
}

#[test]
fn a_press_is_noticed_while_paused() {
    let mut bench = stepping(&[
        when_started(&[log("started")]),
        when_pressed(&[log("pressed")]),
    ]);
    bench.set("D16", Ok(Reading::truth(false)));
    assert_eq!(bench.until(0), Next::Paused);
    bench.set("D16", Ok(Reading::truth(true)));
    bench.until(0);
    bench.set("D16", Ok(Reading::truth(false)));
    assert_eq!(bench.until(0), Next::Paused);
    bench.run.step();
    assert_eq!(bench.until(0), Next::Paused);
    bench.run.step();
    bench.until(100);
    assert_eq!(bench.lines(), ["started", "pressed"]);
    // With nothing to step through, it waits for the next press.
    assert_eq!(bench.run.next_block(), None);
}

#[test]
fn a_block_that_looks_at_a_sensor_again_stays_one_step() {
    let pressed = block("mod:led_button:is_pressed", "is", r#""SOCKET":"D16""#, "");
    let until = named("zonk_wait_until", "until", &slot("CONDITION", &pressed));
    let mut bench = stepping(&[when_started(&[until, log_value(&pressed)])]);
    bench.until(0);
    bench.run.step();
    // First the sensor isn't ready, then the button isn't pressed.
    assert!(matches!(bench.until(100), Next::At(_)));
    bench.set("D16", Ok(Reading::truth(false)));
    assert!(matches!(bench.until(200), Next::At(_)));
    assert_eq!(bench.run.next_block(), None);
    bench.set("D16", Ok(Reading::truth(true)));
    assert_eq!(bench.until(300), Next::Paused);
    assert_eq!(bench.run.next_block().as_deref(), Some("log"));
}

#[test]
fn many_steps_at_one_moment_dont_use_up_the_limits() {
    let inputs = format!("{},{}", number("TIMES", 800.0), slot("DO", &log("x")));
    let many = named("zonk_repeat", "loop", &inputs);
    let mut bench = stepping(&[when_started(&[many])]);
    assert_eq!(blocks_in_order(&mut bench, 5_000).len(), 1_601);
    assert_eq!(bench.lines().len(), 800);
}

#[test]
fn a_running_project_can_be_paused_and_keep_going() {
    let blocks = [wait(1.0), log("one"), log("two"), log("three")];
    let mut bench = Bench::new(&[when_started(&blocks)]);
    bench.until(500);
    assert!(!bench.run.is_stepping());
    bench.run.step();
    assert_eq!(bench.until(60_000), Next::Paused);
    assert!(bench.lines().is_empty());
    bench.run.step();
    assert_eq!(bench.until(60_000), Next::Paused);
    assert_eq!(bench.lines(), ["one"]);
    bench.run.keep_going();
    assert!(!bench.run.is_stepping());
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.lines(), ["one", "two", "three"]);
}
