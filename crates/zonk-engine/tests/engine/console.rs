//! Print and log, and how many lines a second they keep.

use zonk_engine::{
    Report,
    fixtures::{block, log, log_value, slot},
    testing::{Bench, when_started},
};

use crate::blocks::{around, long_text, print, wait, written};

#[test]
fn print_goes_to_the_console_and_log_goes_to_the_log() {
    let mut bench = Bench::new(&[when_started(&[print("for you"), log("for later")])]);
    bench.until(1_000);
    assert_eq!(bench.printed(), ["for you"]);
    assert_eq!(bench.lines(), ["for later"]);
}

#[test]
fn too_many_prints_in_a_second_are_left_out() {
    let mut bench = Bench::new(&[when_started(&[around(
        "zonk_forever",
        &[print("x"), wait(0.01)],
    )])]);
    bench.until(1_995);
    assert_eq!(bench.printed().len(), 100, "50 a second");
    let skipped = bench
        .reports
        .iter()
        .filter(|(_, report)| *report == Report::PrintsSkipped);
    assert_eq!(skipped.count(), 2);
    assert!(bench.lines().is_empty(), "nothing goes in the log");
    let print_long = block(
        "zonk_print",
        "print",
        "",
        &slot("TEXT", &long_text(&"é".repeat(300))),
    );
    let mut long = Bench::new(&[when_started(&[print_long])]);
    long.until(100);
    assert_eq!(long.printed()[0].chars().count(), 200);
}

#[test]
fn too_many_lines_in_a_second_are_left_out() {
    let mut bench = Bench::new(&[when_started(&[around(
        "zonk_forever",
        &[log("x"), wait(0.05)],
    )])]);
    bench.until(1_990);
    assert_eq!(bench.lines().len(), 20);
    let skipped = bench
        .reports
        .iter()
        .filter(|(_, report)| *report == Report::LinesSkipped);
    assert_eq!(skipped.count(), 2);
    let long = written(&[log_value(&long_text(&"é".repeat(300)))]);
    assert_eq!(long[0].chars().count(), 200);
}
