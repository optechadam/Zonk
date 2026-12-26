//! Breakpoints.

use std::{collections::BTreeSet, time::Duration};

use zonk_engine::{
    Doing, Next, Value,
    fixtures::{change, log},
    testing::{Bench, block, number, slot, when_started},
};

use crate::blocks::{
    blocks_in_order, breakpoints, broadcast, broadcast_wait, named, note, stepping, sum, wait,
    when_received, with_count,
};

#[test]
fn a_breakpoint_pauses_every_stack_and_continue_goes_to_the_next_one() {
    let inputs = format!("{},{}", number("TIMES", 3.0), slot("DO", &change("c", 1.0)));
    let three = named("zonk_repeat", "loop", &inputs);
    let mut bench = with_count(&[
        when_started(&[three, log("done")]),
        when_received("never", &[log("no")]),
        when_started(&[wait(5.0), log("late")]),
    ]);
    bench.run.set_breakpoints(breakpoints(&["change"]));
    assert_eq!(bench.until(1_000), Next::Paused);
    let inside = bench.run.inside();
    assert!(inside.paused);
    assert_eq!(inside.next_block.as_deref(), Some("change"));
    assert_eq!(inside.variables, [("count".into(), Value::Number(0.0))]);
    let doing: Vec<_> = inside.stacks.iter().map(|stack| stack.doing).collect();
    assert_eq!(
        doing,
        [Doing::Paused, Doing::NotRunning, Doing::Paused],
        "a stack that started at the same moment pauses before its first block"
    );
    assert_eq!(inside.stacks[0].top, "top");
    assert_eq!(inside.stacks[0].block.as_deref(), Some("change"));
    assert_eq!(inside.stacks[1].block, None);
    assert_eq!(inside.stacks[2].block.as_deref(), Some("wait"));
    assert_eq!(
        inside.timer,
        Duration::ZERO,
        "time stands still while paused"
    );
    // The waiting stack finishes its block, then pauses too.
    for count in [1.0, 2.0] {
        bench.run.keep_going();
        assert_eq!(bench.until(60_000), Next::Paused);
        let inside = bench.run.inside();
        assert_eq!(inside.variables[0].1, Value::Number(count));
        assert_eq!(inside.stacks[0].doing, Doing::Paused);
        assert_eq!(inside.stacks[0].block.as_deref(), Some("change"));
    }
    // Without breakpoints, it runs to the end.
    bench.run.set_breakpoints(BTreeSet::new());
    bench.run.keep_going();
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.lines(), ["late", "done"]);
    assert!(!bench.run.inside().paused);
}

#[test]
fn pause_and_step_work_with_a_breakpoint_and_the_inside_says_what_each_stack_waits_for() {
    let mut bench = Bench::new(&[
        when_started(&[note("A4", 2.0), log("after")]),
        when_started(&[broadcast_wait("go"), log("sent")]),
        when_received("go", &[wait(1.0)]),
        when_started(&[wait(0.5), log("half")]),
    ]);
    bench.until(500);
    let doing: Vec<_> = bench
        .run
        .inside()
        .stacks
        .iter()
        .map(|stack| stack.doing)
        .collect();
    assert_eq!(
        doing,
        [
            Doing::Sound(Duration::from_millis(1_500)),
            Doing::WaitingForStacks,
            Doing::Waiting(Duration::from_millis(500)),
            Doing::NotRunning
        ]
    );
    assert_eq!(bench.run.inside().timer, Duration::from_millis(500));
    bench.run.pause();
    bench.run.pause();
    assert_eq!(bench.until(60_000), Next::Paused);
    assert_eq!(bench.run.inside().next_block.as_deref(), Some("log"));
    bench.run.set_breakpoints(breakpoints(&["log"]));
    bench.run.step();
    assert_eq!(
        bench.until(60_000),
        Next::Paused,
        "the other stack is still paused"
    );
    assert_eq!(bench.lines().len(), 2);
    // A breakpoint on the block a stack is paused at doesn't hold it there.
    bench.run.keep_going();
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.lines().len(), 3);
}

#[test]
fn a_breakpoint_on_an_event_block_pauses_its_stack_each_time_it_starts() {
    let mut bench = Bench::new(&[
        when_started(&[broadcast("go"), wait(1.0), broadcast("go")]),
        when_received("go", &[log("got")]),
    ]);
    bench.run.set_breakpoints(breakpoints(&["received"]));
    for got in [0, 1] {
        assert_eq!(bench.until(60_000), Next::Paused);
        let inside = bench.run.inside();
        assert_eq!(inside.stacks[1].doing, Doing::Paused);
        assert_eq!(inside.stacks[1].block.as_deref(), Some("received"));
        assert_eq!(bench.lines().len(), got, "nothing below it has run");
        bench.run.keep_going();
    }
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.lines(), ["got", "got"]);
    // A stack with nothing under its event block pauses too.
    let mut empty = Bench::new(&[when_started(&[])]);
    empty.run.set_breakpoints(breakpoints(&["top"]));
    assert_eq!(empty.until(0), Next::Paused);
    assert_eq!(empty.run.next_block().as_deref(), Some("top"));
    empty.run.keep_going();
    assert_eq!(empty.until(0), Next::Finished);
}

#[test]
fn a_breakpoint_on_a_value_block_pauses_before_it_is_worked_out() {
    for (breakpoint, shown) in [("times", "times"), ("sum", "sum"), ("log", "log")] {
        let mut bench = Bench::new(&[when_started(&[sum()])]);
        bench.run.set_breakpoints(breakpoints(&[breakpoint]));
        assert_eq!(bench.until(0), Next::Paused, "{breakpoint}");
        let inside = bench.run.inside();
        assert_eq!(inside.next_block.as_deref(), Some(shown));
        assert_eq!(inside.stacks[0].block.as_deref(), Some(shown));
        assert!(bench.lines().is_empty());
        bench.run.keep_going();
        assert_eq!(bench.until(0), Next::Finished);
        assert_eq!(bench.lines(), ["7"]);
    }
}

#[test]
fn blocks_that_begin_together_each_hold_a_breakpoint_from_the_outside_in() {
    // The event block, the log block, the sum and its 1 all begin with the same step.
    let mut bench = Bench::new(&[when_started(&[sum()])]);
    bench
        .run
        .set_breakpoints(breakpoints(&["top", "log", "sum", "times"]));
    let mut order = Vec::new();
    while bench.until(0) == Next::Paused {
        order.push(bench.run.next_block().unwrap());
        bench.run.keep_going();
    }
    assert_eq!(order, ["top", "log", "sum", "times"]);
    assert_eq!(bench.lines(), ["7"]);
    // Step from the event block stops at the block under it, then at the breakpoint inside.
    let mut bench = stepping(&[when_started(&[sum()])]);
    bench.run.set_breakpoints(breakpoints(&["top", "sum"]));
    assert_eq!(blocks_in_order(&mut bench, 9), ["top", "log", "sum"]);
}

#[test]
fn step_stops_only_at_blocks_in_a_stack_unless_a_value_block_is_a_breakpoint() {
    let mut bench = stepping(&[when_started(&[sum(), log("after")])]);
    assert_eq!(blocks_in_order(&mut bench, 9), ["log", "log"]);
    let mut bench = stepping(&[when_started(&[sum(), log("after")])]);
    bench.run.set_breakpoints(breakpoints(&["times"]));
    assert_eq!(blocks_in_order(&mut bench, 9), ["log", "times", "log"]);
    assert_eq!(bench.lines(), ["7", "after"]);
}

#[test]
fn a_breakpoint_on_a_loop_condition_pauses_on_every_pass() {
    let count = block("variables_get", "count", r#""VAR":{"id":"c"}"#, "");
    let inputs = format!("{},{}", slot("A", &count), number("B", 1.0));
    let more = block("zonk_compare", "more", r#""OP":"more""#, &inputs);
    let inputs = format!(
        "{},{}",
        slot("CONDITION", &more),
        slot("DO", &change("c", 1.0))
    );
    let until = block(
        "zonk_repeat_while_until",
        "until",
        r#""MODE":"until""#,
        &inputs,
    );
    let mut bench = with_count(&[when_started(&[until])]);
    bench.run.set_breakpoints(breakpoints(&["more"]));
    let mut seen = Vec::new();
    while bench.until(60_000) == Next::Paused {
        seen.push(bench.run.inside().variables[0].1.clone());
        bench.run.keep_going();
    }
    assert_eq!(seen, [0.0, 1.0, 2.0].map(Value::Number));
}

#[test]
fn a_breakpoint_in_a_wait_until_pauses_only_its_first_look() {
    // "wait until count > 1 + 0" looks again at every tick until another stack changes count.
    let count = block("variables_get", "count", r#""VAR":{"id":"c"}"#, "");
    let inputs = format!("{},{}", number("A", 1.0), number("B", 0.0));
    let limit = block("zonk_math", "limit", r#""OP":"plus""#, &inputs);
    let inputs = format!("{},{}", slot("A", &count), slot("B", &limit));
    let more = block("zonk_compare", "more", r#""OP":"more""#, &inputs);
    let until = named("zonk_wait_until", "until", &slot("CONDITION", &more));
    for breakpoint in ["until", "more", "limit"] {
        let mut bench = with_count(&[
            when_started(&[until.clone(), log("done")]),
            when_started(&[wait(0.5), change("c", 2.0)]),
        ]);
        bench.run.set_breakpoints(breakpoints(&[breakpoint]));
        let mut pauses = 0;
        while bench.until(60_000) == Next::Paused && pauses < 10 {
            pauses += 1;
            bench.run.keep_going();
        }
        assert_eq!(pauses, 1, "{breakpoint}");
        assert_eq!(bench.lines(), ["done"]);
    }
}
