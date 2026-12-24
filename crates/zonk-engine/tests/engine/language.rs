//! Variables, types, sums, comparisons, strings and the timer.

use zonk_engine::{
    Next,
    fixtures::{change, log, log_value, repeat, text, variable},
    testing::{Bench, block, number, project, slot, when_started},
};

use crate::blocks::{broadcast, num, set, two, wait, when_received, with, with_variables, written};

#[test]
fn scripts_take_turns_and_share_variables() {
    let count = |name: &str| {
        repeat(
            3.0,
            &[change("n", 1.0), log_value(&variable("n")), log(name)],
        )
    };
    let mut bench = Bench::new(&[when_started(&[count("a")]), when_started(&[count("b")])]);
    bench.until(0);
    assert_eq!(
        bench.lines(),
        ["1", "a", "2", "b", "3", "a", "4", "b", "5", "a"]
    );
}

#[test]
fn repeat_rounds_and_nests() {
    assert_eq!(written(&[repeat(2.5, &[log("x")])]).len(), 3);
    assert_eq!(written(&[repeat(0.4, &[log("x")])]).len(), 0);
    assert_eq!(written(&[repeat(-3.0, &[log("x")])]).len(), 0);
    assert_eq!(
        written(&[repeat(3.0, &[repeat(2.0, &[log("x")])])]).len(),
        6
    );
}

#[test]
fn if_else_picks_one_side() {
    let choose = |op: &str| {
        let inputs = [
            slot("CONDITION", &two("zonk_compare", op, 1.0, 2.0)),
            slot("DO", &log("yes")),
            slot("ELSE", &log("no")),
        ];
        block("zonk_if_else", "if", "", &inputs.join(","))
    };
    assert_eq!(
        written(&[choose("less"), choose("more"), choose("equal")]),
        ["yes", "no", "no"]
    );
}

#[test]
fn every_comparison_gives_the_right_answer_for_numbers_and_strings() {
    let ops = [
        "less",
        "less_or_equal",
        "equal",
        "not_equal",
        "more_or_equal",
        "more",
    ];
    let strings = |op: &str, left: &str, right: &str| {
        log_value(&with(
            "zonk_compare",
            "c",
            &format!(r#""OP":"{op}""#),
            &[("A", &text("a", left)), ("B", &text("b", right))],
        ))
    };
    for (left, right, answers) in [
        (
            1.0,
            2.0,
            ["true", "true", "false", "true", "false", "false"],
        ),
        (
            2.0,
            2.0,
            ["false", "true", "true", "false", "true", "false"],
        ),
        (
            3.0,
            2.0,
            ["false", "false", "false", "true", "true", "true"],
        ),
    ] {
        let blocks: Vec<String> = ops
            .iter()
            .map(|op| log_value(&two("zonk_compare", op, left, right)))
            .collect();
        assert_eq!(written(&blocks), answers, "{left} and {right}");
    }
    for (left, right, answers) in [
        (
            "apple",
            "banana",
            ["true", "true", "false", "true", "false", "false"],
        ),
        (
            "fly",
            "fly",
            ["false", "true", "true", "false", "true", "false"],
        ),
        (
            "apple",
            "Zebra",
            ["false", "false", "false", "true", "true", "true"],
        ),
    ] {
        let blocks: Vec<String> = ops.iter().map(|op| strings(op, left, right)).collect();
        assert_eq!(written(&blocks), answers, "{left} and {right}");
    }
}

#[test]
fn sums_give_the_right_answers() {
    for (op, answer) in [
        ("plus", "9"),
        ("minus", "5"),
        ("times", "14"),
        ("divide", "3.5"),
    ] {
        assert_eq!(
            written(&[log_value(&two("zonk_math", op, 7.0, 2.0))]),
            [answer]
        );
    }
    assert_eq!(
        written(&[log_value(&two("zonk_remainder", "", -7.0, 3.0))]),
        ["2"]
    );
    assert_eq!(
        written(&[log_value(&two("zonk_whole_part", "", -7.0, 2.0))]),
        ["-4"]
    );
    assert_eq!(
        written(&[log_value(&two("zonk_whole_part", "", 7.0, 2.0))]),
        ["3"]
    );
    let round = block("zonk_round", "r", "", &number("NUMBER", 2.5));
    assert_eq!(written(&[log_value(&round)]), ["3"]);
    let inputs = format!("{},{}", number("FROM", 4.0), number("TO", 4.0));
    assert_eq!(
        written(&[log_value(&block("zonk_random", "r", "", &inputs))]),
        ["4"]
    );
}

#[test]
fn and_or_and_not_work() {
    let yes = two("zonk_compare", "equal", 1.0, 1.0);
    let both = |kind: &str| block(kind, "b", "", &slot("A", &yes));
    assert_eq!(
        written(&[
            log_value(&both("zonk_and")),
            log_value(&both("zonk_or")),
            log_value(&both("zonk_not")),
            log_value(&block("zonk_not", "n", "", "")),
        ]),
        ["false", "true", "false", "true"]
    );
}

#[test]
fn variables_start_at_zero_and_keep_their_value_when_a_script_restarts() {
    let mut bench = Bench::new(&[
        when_started(&[broadcast("go"), wait(0.1), broadcast("go")]),
        when_received("go", &[change("n", 1.0), log_value(&variable("n"))]),
    ]);
    bench.until(1_000);
    assert_eq!(bench.lines(), ["1", "2"]);
}

#[test]
fn a_project_with_messages_in_its_variable_list_runs() {
    // As Blockly saves it: the message "go" is kept beside the variable.
    let stacks = project(&[
        when_started(&[broadcast("go")]),
        when_received("go", &[change("n", 1.0), log_value(&variable("n"))]),
    ]);
    let text = stacks.replacen(
        '{',
        r#"{"variables":[{"name":"go","id":"go","type":"message"},{"name":"num","id":"n","type":"Number"}],"#,
        1,
    );
    let mut bench = Bench::from_text(&text);
    bench.until(1_000);
    assert_eq!(bench.lines(), ["1"]);
    assert_eq!(bench.problems(), Vec::<String>::new());
}

#[test]
fn each_variable_starts_with_the_value_of_its_type() {
    let mut bench = with_variables(
        &[
            ("n", "Number"),
            ("s", "String"),
            ("b", "Boolean"),
            ("old", ""),
        ],
        &[
            log_value(&variable("n")),
            log_value(&variable("s")),
            log_value(&variable("b")),
            log_value(&variable("old")),
        ],
    );
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.lines(), ["0", "", "false", "0"]);
}

#[test]
fn a_variable_keeps_what_is_put_in_it() {
    let mut bench = with_variables(
        &[("n", "Number"), ("s", "String")],
        &[
            set("s", &text("t", "cat")),
            log_value(&variable("s")),
            change("n", 2.0),
            change("n", 0.5),
            log_value(&variable("n")),
        ],
    );
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.problems(), Vec::<String>::new());
    assert_eq!(bench.lines(), ["cat", "2.5"]);
}

#[test]
fn strings_join_repeat_and_compare_exactly() {
    let same = |left: &str, right: &str| {
        with(
            "zonk_compare",
            "c",
            r#""OP":"equal""#,
            &[("A", left), ("B", right)],
        )
    };
    let lowercase = with("zonk_lowercase", "l", "", &[("TEXT", &text("t", "Yes"))]);
    assert_eq!(
        written(&[
            log_value(&with(
                "zonk_join",
                "j",
                "",
                &[("A", &text("a", "ice")), ("B", &text("b", "cream"))]
            )),
            log_value(&with(
                "zonk_string_times",
                "x",
                "",
                &[("TEXT", &text("t", "ha")), ("TIMES", &num(3.0))]
            )),
            log_value(&same(&text("a", "Yes"), &text("b", "yes"))),
            log_value(&same(&lowercase, &text("b", "yes"))),
            log_value(&with(
                "zonk_contains",
                "c",
                "",
                &[
                    ("TEXT", &text("t", "butterfly")),
                    ("PART", &text("p", "fly"))
                ]
            )),
            log_value(&with(
                "zonk_length",
                "l",
                "",
                &[("TEXT", &text("t", "héllo"))]
            )),
            log_value(&two("zonk_compare", "not_equal", 1.0, 2.0)),
            log_value(&with(
                "zonk_compare",
                "c",
                r#""OP":"less""#,
                &[("A", &text("a", "apple")), ("B", &text("b", "banana"))]
            )),
        ]),
        [
            "icecream", "hahaha", "false", "true", "true", "5", "true", "true"
        ]
    );
}

#[test]
fn blocks_turn_one_type_into_another() {
    let sum = with(
        "zonk_math",
        "s",
        r#""OP":"plus""#,
        &[("A", &num(0.1)), ("B", &num(0.2))],
    );
    let as_number = with("zonk_as_number", "a", "", &[("TEXT", &text("t", " 42 "))]);
    let yes = block("zonk_boolean", "y", r#""BOOL":"true""#, "");
    assert_eq!(
        written(&[
            log_value(&with(
                "zonk_math",
                "m",
                r#""OP":"plus""#,
                &[("A", &as_number), ("B", &num(1.0))]
            )),
            log_value(&with(
                "zonk_is_number",
                "i",
                "",
                &[("TEXT", &text("t", "4x"))]
            )),
            log_value(&with("zonk_number_as_string", "w", "", &[("NUMBER", &sum)])),
            log_value(&with(
                "zonk_format",
                "f",
                "",
                &[("NUMBER", &num(2.675)), ("PLACES", &num(2.0))]
            )),
            log_value(&with("zonk_boolean_as_string", "b", "", &[("VALUE", &yes)])),
        ]),
        ["43", "false", "0.30000000000000004", "2.68", "true"]
    );
}

#[test]
fn a_string_that_isnt_a_number_stops_only_that_script() {
    let as_number = with("zonk_as_number", "a", "", &[("TEXT", &text("t", "4x"))]);
    let mut bench = Bench::new(&[
        when_started(&[log_value(&as_number), log("never")]),
        when_started(&[wait(0.1), log("still going")]),
    ]);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.problems(), ["0 a not_a_number"]);
    assert_eq!(bench.lines(), ["still going"]);
}

#[test]
fn a_string_too_long_to_hold_stops_the_script() {
    let huge = with(
        "zonk_string_times",
        "x",
        "",
        &[("TEXT", &text("t", "ha")), ("TIMES", &num(1e9))],
    );
    let mut bench = Bench::new(&[when_started(&[log_value(&huge), log("never")])]);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.problems(), ["0 x string_too_long"]);
    assert_eq!(bench.lines(), Vec::<&str>::new());
}

#[test]
fn the_timer_counts_seconds_and_resets() {
    let timer = log_value(&block("zonk_timer", "t", "", ""));
    let reset = block("zonk_reset_timer", "r", "", "");
    assert_eq!(
        written(&[wait(1.5), timer.clone(), reset, wait(0.2512), timer]),
        ["1.5", "0.25"]
    );
}

#[test]
fn dividing_by_zero_stops_only_that_script() {
    let divide = log_value(&two("zonk_math", "divide", 1.0, 0.0));
    let mut bench = Bench::new(&[
        when_started(&[divide, log("never")]),
        when_started(&[wait(0.1), log("still going")]),
    ]);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.problems(), ["0 two divided_by_zero"]);
    assert_eq!(bench.lines(), ["still going"]);
}

#[test]
fn the_whole_part_of_dividing_by_zero_stops_the_script_too() {
    let whole = log_value(&two("zonk_whole_part", "", 7.0, 0.0));
    let mut bench = Bench::new(&[when_started(&[whole, log("never")])]);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.problems(), ["0 two divided_by_zero"]);
    assert_eq!(bench.lines(), Vec::<&str>::new());
}
