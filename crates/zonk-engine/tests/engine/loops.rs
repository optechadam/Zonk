//! Wait until, repeat until, repeat while, and stopping a loop.

use zonk_engine::{
    Next, Reading,
    fixtures::{change, log, log_value, repeat, variable},
    testing::{Bench, block, number, slot, when_started, with_next},
};

use crate::blocks::{around, written};

#[test]
fn wait_until_looks_again_each_tick() {
    let pressed = block("mod:led_button:is_pressed", "is", r#""SOCKET":"D16""#, "");
    let until = block("zonk_wait_until", "until", "", &slot("CONDITION", &pressed));
    let mut bench = Bench::new(&[when_started(&[until, log("go")])]);
    bench.set("D16", Ok(Reading::truth(false)));
    bench.until(1_000);
    assert!((100..=102).contains(&bench.turns), "{} turns", bench.turns);
    bench.set("D16", Ok(Reading::truth(true)));
    assert_eq!(bench.until(1_100), Next::Finished);
    assert_eq!(bench.reports[0].0, 1_010);
}

#[test]
fn repeat_until_stops_when_it_is_true() {
    let inputs = format!("{},{}", slot("A", &variable("n")), number("B", 3.0));
    let enough = block("zonk_compare", "c", r#""OP":"equal""#, &inputs);
    let inputs = format!(
        "{},{}",
        slot("CONDITION", &enough),
        slot("DO", &change("n", 1.0))
    );
    let until = block("zonk_repeat_while_until", "u", r#""MODE":"until""#, &inputs);
    assert_eq!(written(&[until, log_value(&variable("n"))]), ["3"]);
}

#[test]
fn repeat_while_goes_on_while_it_is_true_and_checks_first() {
    let below = |limit: f64| {
        let inputs = format!("{},{}", slot("A", &variable("n")), number("B", limit));
        block("zonk_compare", "c", r#""OP":"less""#, &inputs)
    };
    let repeat = |limit: f64| {
        let inputs = format!(
            "{},{}",
            slot("CONDITION", &below(limit)),
            slot("DO", &with_next(&change("n", 1.0), &[log("pass")])),
        );
        block("zonk_repeat_while_until", "w", r#""MODE":"while""#, &inputs)
    };
    assert_eq!(
        written(&[repeat(3.0), log_value(&variable("n"))]),
        ["pass", "pass", "pass", "3"]
    );
    // False from the start, it never runs what is inside.
    assert_eq!(written(&[repeat(0.0), log_value(&variable("n"))]), ["0"]);
}

#[test]
fn stop_this_loop_leaves_only_the_closest_loop() {
    let stop = block("zonk_stop", "stop", r#""WHAT":"loop""#, "");
    // The inner repeat ends at once each time; the outer one still counts its own passes.
    let inner = repeat(5.0, &[log("in"), stop.clone(), log("never")]);
    let outer = repeat(2.0, &[inner, log("out")]);
    assert_eq!(
        written(&[outer, log("done")]),
        ["in", "out", "in", "out", "done"]
    );
    // A forever ends, and the blocks under it run.
    let forever = around("zonk_forever", &[change("n", 1.0), stop]);
    assert_eq!(written(&[forever, log_value(&variable("n"))]), ["1"]);
}
