//! Values out of range, problems, broken parts, and sharing each tick fairly.

use std::time::Duration;

use zonk_engine::{
    Next, Report,
    fixtures::{change, log, log_value, repeat, variable},
    testing::{Bench, block, number, project, when_started, with_next},
};

use crate::blocks::{
    around, broadcast, broadcast_wait, buzzer, light, note, stop, two, wait, when_received,
};

#[test]
fn values_out_of_range_are_moved_to_the_nearest_allowed_one() {
    // Each block with a huge and a tiny number, and when the light after it comes on.
    let flash = block(
        "mod:led_button:flash_morse",
        "f",
        r#""SOCKET":"D16","CODE":".""#,
        "",
    );
    let tune = buzzer("play_tune", r#","TUNE":"t""#);
    let tempo = |beats| block("zonk_set_tempo", "tempo", "", &number("TEMPO", beats));
    let dot = |seconds| block("zonk_set_morse_dot", "dot", "", &number("SECONDS", seconds));
    for (blocks, done) in [
        (vec![note("A4", 1e300)], 60_000),
        (vec![note("A4", -1.0)], 0),
        (vec![wait(1e300)], 86_400_000),
        (vec![tempo(1e9), tune.clone()], 120),
        (vec![tempo(0.0), tune], 3_000),
        (vec![dot(99.0), flash.clone()], 8_000),
        (vec![dot(0.0), flash], 400),
    ] {
        let mut stack = blocks;
        stack.push(log("done"));
        let text = project(&[when_started(&stack)]);
        let tunes = r#"{"zonk_tunes":[{"id":"t","name":"one beat","notes":"A4:1"}],"#;
        let mut bench = Bench::from_text(&text.replacen('{', tunes, 1));
        assert_eq!(bench.until(90_000_000), Next::Finished);
        assert_eq!(
            bench.reports,
            [(done, Report::Wrote("done".into()))],
            "{text}"
        );
    }
    for (hz, told) in [(1e300, "0 D5 5000"), (-3.0, "0 D5 20")] {
        let start = block(
            "mod:buzzer:start_tone",
            "start",
            r#""SOCKET":"D5""#,
            &number("HZ", hz),
        );
        let mut bench = Bench::new(&[when_started(&[start])]);
        assert_eq!(bench.until(1_000), Next::KeepingOn);
        assert_eq!(bench.devices.told, [told]);
    }
}

#[test]
fn loops_with_no_waiting_in_them_still_rest_until_the_next_tick() {
    for busy in [wait(0.0), wait(-1.0), note("A4", 0.0)] {
        let mut bench = Bench::new(&[
            when_started(&[around("zonk_forever", &[busy])]),
            when_started(&[around("zonk_forever", &[wait(0.003)])]),
            when_started(&[around("zonk_forever", &[change("n", 1.0)])]),
        ]);
        bench.until(1_000);
        assert!(bench.turns <= 101, "{} turns", bench.turns);
    }
}

#[test]
fn broadcast_and_wait_ends_when_the_other_script_has_a_problem() {
    let mut bench = Bench::new(&[
        when_started(&[broadcast_wait("go"), log("after")]),
        when_received("go", &[note("A4", 0.5)]),
    ]);
    bench.until(100);
    bench.devices.broken = true;
    bench.until(1_000);
    assert_eq!(bench.problems(), ["475 note pin_failed"]);
    assert_eq!(bench.lines(), ["after"]);
}

#[test]
fn the_same_problem_is_reported_once_a_second() {
    let divide = log_value(&two("zonk_math", "divide", 1.0, 0.0));
    let mut bench = Bench::new(&[
        when_started(&[around("zonk_forever", &[broadcast("go")])]),
        when_received("go", &[divide]),
    ]);
    bench.until(2_500);
    let name = "two divided_by_zero";
    assert_eq!(
        bench.problems(),
        [
            format!("0 {name}"),
            format!("1000 {name}"),
            format!("2000 {name}")
        ]
    );
}

#[test]
fn a_message_nobody_receives_keeps_the_beat() {
    let mut bench = Bench::new(&[when_started(&[repeat(
        3.0,
        &[note("A4", 0.25), broadcast_wait("nobody")],
    )])]);
    let (mut now, mut due) = (Duration::ZERO, Vec::new());
    while let Next::At(next) = bench.run.advance(now, &mut bench.devices) {
        due.push(next.as_millis());
        now = next + Duration::from_millis(3);
    }
    assert_eq!(due, [225, 250, 475, 500, 725, 750]);
}

#[test]
fn stop_works_in_the_middle_of_a_tune() {
    let play = buzzer("play_morse", r#","CODE":"---""#);
    let mut bench = Bench::new(&[when_started(&[around("zonk_forever", &[play])])]);
    bench.until(200);
    bench.run.stop(&mut bench.devices).unwrap();
    assert_eq!(bench.devices.told.last().unwrap(), "0 all safe");
    assert_eq!(
        bench
            .run
            .advance(Duration::from_secs(1), &mut bench.devices),
        Next::Finished
    );
}

#[test]
fn a_broken_output_stops_the_script_that_used_it() {
    let mut bench = Bench::new(&[
        when_started(&[light("on"), log("never")]),
        when_started(&[log("fine")]),
    ]);
    bench.devices.broken = true;
    assert_eq!(
        bench.until(1_000),
        Next::Finished,
        "nothing is on, so it doesn't wait for Stop"
    );
    assert_eq!(bench.problems(), ["0 light pin_failed"]);
    assert_eq!(bench.lines(), ["fine"]);
}

#[test]
fn a_sound_that_cannot_be_ended_is_reported() {
    let mut bench = Bench::new(&[when_started(&[note("A4", 0.5), log("never")])]);
    bench.until(100);
    bench.devices.broken = true;
    bench.until(1_000);
    assert_eq!(bench.problems(), ["475 note pin_failed"]);
    assert!(bench.lines().is_empty());
    let mut bench = Bench::new(&[
        when_started(&[note("A4", 0.5)]),
        when_started(&[wait(0.1), stop("others")]),
    ]);
    bench.until(50);
    bench.devices.broken = true;
    bench.until(1_000);
    assert_eq!(bench.problems(), ["100 note pin_failed"]);
}

#[test]
fn tight_loops_share_each_tick_fairly() {
    let names: Vec<String> = (0..10).map(|place| format!("v{place}")).collect();
    let mut stacks: Vec<String> = names
        .iter()
        .map(|name| when_started(&[around("zonk_forever", &[change(name, 1.0)])]))
        .collect();
    let report = names
        .iter()
        .map(|name| log_value(&variable(name)))
        .collect::<Vec<_>>();
    stacks.push(with_next(&when_started(&[wait(1.0)]), &[]));
    let mut last = vec![wait(1.0)];
    last.extend(report);
    stacks.push(when_started(&last));
    let mut bench = Bench::new(&stacks);
    bench.until(1_000);
    assert!(bench.turns <= 102, "once each tick, not {}", bench.turns);
    let counts: Vec<f64> = bench
        .lines()
        .iter()
        .map(|line| line.parse().unwrap())
        .collect();
    assert_eq!(counts.len(), 10);
    let (least, most) = counts.iter().fold((f64::MAX, 0.0), |(least, most), count| {
        (count.min(least), count.max(most))
    });
    assert!(least > 5_000.0 && most - least <= 100.0, "{counts:?}");
}

#[test]
fn a_wait_ends_on_time_beside_many_busy_loops() {
    let mut stacks = vec![when_started(&[around("zonk_forever", &[change("n", 1.0)])]); 199];
    stacks.push(when_started(&[wait(0.5), log("on time")]));
    let mut bench = Bench::new(&stacks);
    bench.until(600);
    assert_eq!(bench.reports[0], (500, Report::Wrote("on time".into())));
}
