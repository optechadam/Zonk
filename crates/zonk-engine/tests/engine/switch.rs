//! Switch, case and default: one value picks which blocks run.

use zonk_engine::{
    BlockError, Program, Type,
    fixtures::{log, text},
    testing::{block, block_error, catalog, project, slot, when_started, with_next},
};

use crate::blocks::{around, blocks_in_order, num, stepping, stop, written};

/// Blocks one under the other, or nothing if there are none.
fn stack(blocks: &[String]) -> Option<String> {
    let (top, below) = blocks.split_first()?;
    Some(with_next(top, below))
}

/// A switch on `value`, with each case's saved value and its blocks, and a default's blocks.
fn switch(id: &str, value: &str, cases: &[(&str, Vec<String>)], default: &[String]) -> String {
    let fields: Vec<_> = cases
        .iter()
        .enumerate()
        .map(|(number, (case, _))| format!(r#""CASE{number}":{case}"#))
        .collect();
    let mut slots = vec![slot("VALUE", value)];
    for (number, (_, blocks)) in cases.iter().enumerate() {
        slots.extend(stack(blocks).map(|inside| slot(&format!("DO{number}"), &inside)));
    }
    slots.extend(stack(default).map(|inside| slot("DEFAULT", &inside)));
    block("zonk_switch", id, &fields.join(","), &slots.join(","))
}

/// A number switch with cases 1, 2 and 3, each writing its name, and a default if `default`.
fn one_two_three(value: f64, default: bool) -> String {
    let cases = [("1", "one"), ("2", "two"), ("3", "three")]
        .map(|(case, word)| (case, vec![log(word)]));
    let default = if default { vec![log("other")] } else { vec![] };
    switch("sw", &num(value), &cases, &default)
}

fn problem(blocks: &[String]) -> (BlockError, Option<String>) {
    let problem = Program::read(&project(&[when_started(blocks)]), &catalog()).unwrap_err();
    (block_error(&problem.error), problem.block)
}

#[test]
fn a_number_switch_runs_only_the_matching_case() {
    for (value, wrote) in [
        (1.0, "one"),
        (2.0, "two"),
        (3.0, "three"),
        (4.0, "other"),
        (2.5, "other"),
    ] {
        let blocks = [one_two_three(value, true), log("after")];
        assert_eq!(written(&blocks), [wrote, "after"], "{value}");
    }
}

#[test]
fn with_no_match_and_no_default_nothing_in_the_switch_runs() {
    let blocks = [one_two_three(7.0, false), log("after")];
    assert_eq!(written(&blocks), ["after"]);
}

#[test]
fn a_case_runs_all_its_blocks_and_none_of_the_next_case() {
    let cases = [
        ("1", vec![log("a"), log("b")]),
        ("2", vec![log("c")]),
        ("3", vec![]),
    ];
    let blocks = |value| [switch("sw", &num(value), &cases, &[log("d")]), log("after")];
    assert_eq!(written(&blocks(1.0)), ["a", "b", "after"]);
    assert_eq!(written(&blocks(2.0)), ["c", "after"]);
    // A case with no blocks does nothing, rather than going on to the default.
    assert_eq!(written(&blocks(3.0)), ["after"]);
}

#[test]
fn a_string_switch_matches_the_exact_string() {
    let cases = [
        (r#""go""#, vec![log("going")]),
        (r#""stop""#, vec![log("stopping")]),
        (r#""""#, vec![log("empty")]),
    ];
    let blocks = |words| [switch("sw", &text("v", words), &cases, &[log("other")])];
    assert_eq!(written(&blocks("go")), ["going"]);
    assert_eq!(written(&blocks("stop")), ["stopping"]);
    assert_eq!(written(&blocks("")), ["empty"]);
    // Capitals and spaces count.
    assert_eq!(written(&blocks("Go")), ["other"]);
    assert_eq!(written(&blocks("go ")), ["other"]);
}

#[test]
fn a_switch_with_no_cases_runs_its_default() {
    let blocks = [switch("sw", &num(1.0), &[], &[log("other")])];
    assert_eq!(written(&blocks), ["other"]);
}

#[test]
fn switches_inside_each_other_each_pick_their_own_case() {
    let inner = |value| {
        switch(
            "inner",
            &num(value),
            &[("1", vec![log("inner one")])],
            &[log("inner other")],
        )
    };
    let outer = switch(
        "outer",
        &num(1.0),
        &[("1", vec![inner(5.0), log("outer one")])],
        &[inner(1.0)],
    );
    assert_eq!(written(&[outer]), ["inner other", "outer one"]);
}

#[test]
fn stop_this_loop_inside_a_case_leaves_the_loop() {
    let leave = switch(
        "sw",
        &num(1.0),
        &[("1", vec![log("x"), stop("loop")])],
        &[],
    );
    let blocks = [around("zonk_forever", &[leave]), log("after")];
    assert_eq!(written(&blocks), ["x", "after"]);
    // And from the default too.
    let leave = switch("sw", &num(9.0), &[("1", vec![])], &[log("y"), stop("loop")]);
    let blocks = [around("zonk_forever", &[leave]), log("after")];
    assert_eq!(written(&blocks), ["y", "after"]);
}

#[test]
fn step_by_step_goes_from_the_switch_to_the_matching_case() {
    let mut bench = stepping(&[when_started(&[one_two_three(2.0, true)])]);
    assert_eq!(blocks_in_order(&mut bench, 9), ["sw", "log"]);
    assert_eq!(bench.lines(), ["two"]);
}

#[test]
fn a_switch_checks_a_number_or_a_string_and_not_a_boolean() {
    let truth = block("zonk_boolean", "truth", r#""BOOL":"true""#, "");
    let blocks = [switch("sw", &truth, &[("true", vec![])], &[])];
    assert_eq!(
        problem(&blocks),
        (BlockError::SwitchOnBoolean, Some("truth".into()))
    );
}

#[test]
fn each_case_has_the_type_of_the_value_its_switch_checks() {
    let number_with_string = switch("sw", &num(1.0), &[("1", vec![]), (r#""2""#, vec![])], &[]);
    assert_eq!(
        problem(&[number_with_string]),
        (
            BlockError::CaseWrongType {
                needs: Type::Number,
                found: Type::String
            },
            Some("sw".into())
        )
    );
    let string_with_number = switch("sw", &text("v", "a"), &[("2", vec![])], &[]);
    assert_eq!(
        problem(&[string_with_number]),
        (
            BlockError::CaseWrongType {
                needs: Type::String,
                found: Type::Number
            },
            Some("sw".into())
        )
    );
}

#[test]
fn two_cases_with_the_same_value_are_refused() {
    let numbers = switch("sw", &num(1.0), &[("3", vec![]), ("3.0", vec![])], &[]);
    let twice = |case: &str| BlockError::CaseTwice { case: case.into() };
    assert_eq!(problem(&[numbers]), (twice("3"), Some("sw".into())));
    let strings = switch(
        "sw",
        &text("v", "a"),
        &[(r#""hi""#, vec![]), (r#""hi""#, vec![])],
        &[],
    );
    assert_eq!(problem(&[strings]), (twice(r#""hi""#), Some("sw".into())));
    // Different capitals are different cases.
    let capitals = switch(
        "sw",
        &text("v", "a"),
        &[(r#""hi""#, vec![]), (r#""Hi""#, vec![])],
        &[],
    );
    assert_eq!(written(&[capitals, log("fine")]), ["fine"]);
    // A long string is cut short in the message.
    let long = format!(r#""{}""#, "a".repeat(100));
    let strings = switch(
        "sw",
        &text("v", "a"),
        &[(&long, vec![]), (&long, vec![])],
        &[],
    );
    let (BlockError::CaseTwice { case }, _) = problem(&[strings]) else {
        panic!("not a case twice");
    };
    assert!(case.len() < 40 && case.ends_with("…\""), "{case}");
}

#[test]
fn an_empty_value_or_case_is_an_empty_space() {
    let no_value = block("zonk_switch", "sw", r#""CASE0":1"#, "");
    assert_eq!(problem(&[no_value]), (BlockError::EmptySlot, Some("sw".into())));
    let empty_case = switch("sw", &num(1.0), &[("null", vec![])], &[]);
    assert_eq!(
        problem(&[empty_case]),
        (BlockError::EmptySlot, Some("sw".into()))
    );
}

/// A project with a function `f` that gives back a number, built from these blocks, and used.
fn function_with(blocks: &[String]) -> String {
    let define = with_next(&block("zonk_function", "def", r#""FUNCTION":"f""#, ""), blocks);
    let call = block(
        "zonk_log",
        "log",
        "",
        &slot("TEXT", &block("zonk_call_value", "call", r#""FUNCTION":"f""#, "")),
    );
    project(&[when_started(&[call]), define]).replacen(
        '{',
        r#"{"zonk_functions":[{"id":"f","name":"pick","inputs":[],"gives":"Number"}],"#,
        1,
    )
}

#[test]
fn a_function_returns_from_a_switch_only_if_every_case_and_a_default_do() {
    let give = |value: f64| {
        block(
            "zonk_return_value",
            "give",
            "",
            &slot("VALUE", &num(value)),
        )
    };
    let every = switch(
        "sw",
        &num(2.0),
        &[("1", vec![give(10.0)]), ("2", vec![give(20.0)])],
        &[give(0.0)],
    );
    assert!(Program::read(&function_with(&[every]), &catalog()).is_ok());
    let missing = BlockError::MissingReturn {
        function: "pick".into(),
        kind: Type::Number,
    };
    for short in [
        // No default: a value no case matches goes past the switch.
        switch("sw", &num(2.0), &[("1", vec![give(10.0)])], &[]),
        // One case doesn't return.
        switch(
            "sw",
            &num(2.0),
            &[("1", vec![give(10.0)]), ("2", vec![log("x")])],
            &[give(0.0)],
        ),
    ] {
        let problem = Program::read(&function_with(&[short]), &catalog()).unwrap_err();
        assert_eq!(block_error(&problem.error), missing);
    }
}
