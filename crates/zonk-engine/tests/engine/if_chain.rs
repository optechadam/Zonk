//! One "if" block that holds a chain: "if", then any number of "else if", then an "else" if
//! there is one. The first part whose condition is true runs, and no other.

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

fn truth(value: bool) -> String {
    block("zonk_boolean", "b", &format!(r#""BOOL":"{value}""#), "")
}

/// An "if" with a part for each condition, empty if `None`, and an "else" if `otherwise` has one.
/// The first part's slots are `CONDITION` and `DO`, as they always were; the next ones are
/// numbered from 1.
fn chain(
    id: &str,
    parts: &[(Option<String>, Vec<String>)],
    otherwise: Option<&[String]>,
) -> String {
    let mut slots = Vec::new();
    for (number, (condition, blocks)) in parts.iter().enumerate() {
        let end = if number == 0 {
            String::new()
        } else {
            number.to_string()
        };
        slots.extend(
            condition
                .iter()
                .map(|inside| slot(&format!("CONDITION{end}"), inside)),
        );
        slots.extend(stack(blocks).map(|inside| slot(&format!("DO{end}"), &inside)));
    }
    slots.extend(
        otherwise
            .and_then(stack)
            .map(|inside| slot("ELSE", &inside)),
    );
    block("zonk_if", id, "", &slots.join(","))
}

/// "if", two "else if" and an "else", with these conditions, each part writing its name.
fn three_and_else(conditions: [bool; 3]) -> String {
    let parts = conditions
        .iter()
        .zip(["first", "second", "third"])
        .map(|(&condition, word)| (Some(truth(condition)), vec![log(word)]))
        .collect::<Vec<_>>();
    chain("if", &parts, Some(&[log("else")]))
}

/// A condition that stops the script if it is ever checked: "x" isn't a number.
fn stops_if_checked() -> String {
    let broken = block(
        "zonk_as_number",
        "broken",
        "",
        &slot("TEXT", &text("t", "x")),
    );
    block(
        "zonk_compare",
        "c",
        r#""OP":"equal""#,
        &[slot("A", &broken), slot("B", &num(1.0))].join(","),
    )
}

#[test]
fn only_the_first_true_part_runs() {
    for (conditions, wrote) in [
        ([true, false, false], "first"),
        ([false, true, false], "second"),
        ([false, false, true], "third"),
        ([true, true, true], "first"),
        ([false, true, true], "second"),
        ([false, false, false], "else"),
    ] {
        let blocks = [three_and_else(conditions), log("after")];
        assert_eq!(written(&blocks), [wrote, "after"], "{conditions:?}");
    }
}

#[test]
fn with_no_else_and_nothing_true_nothing_in_it_runs() {
    let parts = [
        (Some(truth(false)), vec![log("first")]),
        (Some(truth(false)), vec![log("second")]),
    ];
    assert_eq!(
        written(&[chain("if", &parts, None), log("after")]),
        ["after"]
    );
    let one = [(Some(truth(false)), vec![log("first")])];
    assert_eq!(written(&[chain("if", &one, None), log("after")]), ["after"]);
    assert_eq!(
        written(&[chain(
            "if",
            &[(Some(truth(true)), vec![log("first")])],
            None
        )]),
        ["first"]
    );
}

#[test]
fn an_else_with_no_else_if_is_if_else() {
    let parts = |condition| [(Some(truth(condition)), vec![log("yes")])];
    assert_eq!(
        written(&[chain("if", &parts(true), Some(&[log("no")]))]),
        ["yes"]
    );
    assert_eq!(
        written(&[chain("if", &parts(false), Some(&[log("no")]))]),
        ["no"]
    );
}

#[test]
fn conditions_after_the_true_one_are_not_checked() {
    let parts = [
        (Some(truth(true)), vec![log("first")]),
        (Some(stops_if_checked()), vec![log("second")]),
    ];
    assert_eq!(
        written(&[chain("if", &parts, Some(&[log("else")]))]),
        ["first"]
    );
}

#[test]
fn an_empty_else_if_counts_as_false_like_an_empty_if() {
    let parts = [
        (Some(truth(false)), vec![log("first")]),
        (None, vec![log("never")]),
        (Some(truth(true)), vec![log("third")]),
    ];
    assert_eq!(written(&[chain("if", &parts, None)]), ["third"]);
    // A part with nothing at all still keeps the parts after it in their places.
    let gap = [
        (Some(truth(false)), vec![log("first")]),
        (None, vec![]),
        (Some(truth(true)), vec![log("third")]),
    ];
    assert_eq!(written(&[chain("if", &gap, None)]), ["third"]);
    let empty_if = [(None, vec![log("never")])];
    assert_eq!(
        written(&[chain("if", &empty_if, Some(&[log("else")]))]),
        ["else"]
    );
}

#[test]
fn an_else_if_condition_must_be_a_boolean() {
    let parts = [
        (Some(truth(false)), vec![log("first")]),
        (Some(num(1.0)), vec![log("second")]),
    ];
    let problem = Program::read(
        &project(&[when_started(&[chain("if", &parts, None)])]),
        &catalog(),
    )
    .unwrap_err();
    assert_eq!(
        block_error(&problem.error),
        BlockError::WrongType {
            needs: Type::Boolean,
            found: Type::Number
        }
    );
}

#[test]
fn chains_inside_each_other_each_pick_their_own_part() {
    let inner = |id| {
        chain(
            id,
            &[
                (Some(truth(false)), vec![log("inner first")]),
                (Some(truth(true)), vec![log("inner second")]),
            ],
            None,
        )
    };
    let outer = chain(
        "outer",
        &[
            (Some(truth(false)), vec![log("outer first")]),
            (Some(truth(true)), vec![inner("in"), log("outer second")]),
        ],
        Some(&[log("outer else")]),
    );
    assert_eq!(written(&[outer]), ["inner second", "outer second"]);
}

#[test]
fn stop_this_loop_inside_any_part_leaves_the_loop() {
    let leave_in = |which: usize| {
        let mut parts = vec![
            (Some(truth(which == 0)), vec![log("a")]),
            (Some(truth(which == 1)), vec![log("b")]),
        ];
        let mut otherwise = vec![log("c")];
        match parts.get_mut(which) {
            Some((_, blocks)) => blocks.push(stop("loop")),
            None => otherwise.push(stop("loop")),
        }
        chain("if", &parts, Some(&otherwise))
    };
    for (which, wrote) in [(0, "a"), (1, "b"), (2, "c")] {
        let blocks = [around("zonk_forever", &[leave_in(which)]), log("after")];
        assert_eq!(written(&blocks), [wrote, "after"], "{which}");
    }
}

#[test]
fn step_by_step_goes_from_the_if_to_the_part_that_runs() {
    let mut bench = stepping(&[when_started(&[three_and_else([false, true, false])])]);
    assert_eq!(blocks_in_order(&mut bench, 9), ["if", "log"]);
    let mut bench = stepping(&[when_started(&[three_and_else([false, false, false])])]);
    assert_eq!(blocks_in_order(&mut bench, 9), ["if", "log"]);
}

/// A project with a function `f` that gives back a number, built from these blocks, and used.
fn function_with(blocks: &[String]) -> String {
    let define = with_next(
        &block("zonk_function", "def", r#""FUNCTION":"f""#, ""),
        blocks,
    );
    let call = block(
        "zonk_log",
        "log",
        "",
        &slot(
            "TEXT",
            &block("zonk_call_value", "call", r#""FUNCTION":"f""#, ""),
        ),
    );
    project(&[when_started(&[call]), define]).replacen(
        '{',
        r#"{"zonk_functions":[{"id":"f","name":"pick","inputs":[],"gives":"Number"}],"#,
        1,
    )
}

#[test]
fn a_function_returns_from_a_chain_only_if_every_part_and_an_else_do() {
    let give = |value: f64| block("zonk_return_value", "give", "", &slot("VALUE", &num(value)));
    let parts = |second: String| {
        [
            (Some(truth(false)), vec![give(1.0)]),
            (Some(truth(true)), vec![second]),
        ]
    };
    let every = chain("if", &parts(give(2.0)), Some(&[give(3.0)]));
    assert!(Program::read(&function_with(&[every]), &catalog()).is_ok());
    let missing = BlockError::MissingReturn {
        function: "pick".into(),
        kind: Type::Number,
    };
    for short in [
        // No else: when nothing is true, it goes past the chain.
        chain("if", &parts(give(2.0)), None),
        // An "else if" doesn't return.
        chain("if", &parts(log("x")), Some(&[give(3.0)])),
    ] {
        let problem = Program::read(&function_with(&[short]), &catalog()).unwrap_err();
        assert_eq!(block_error(&problem.error), missing);
    }
}

#[test]
fn an_older_if_else_block_runs_as_the_if_with_an_else() {
    let older = |condition| {
        block(
            "zonk_if_else",
            "old",
            "",
            &[
                slot("CONDITION", &truth(condition)),
                slot("DO", &log("yes")),
                slot("ELSE", &log("no")),
            ]
            .join(","),
        )
    };
    assert_eq!(written(&[older(true), log("after")]), ["yes", "after"]);
    assert_eq!(written(&[older(false), log("after")]), ["no", "after"]);
    // It counts as an end for a function the same way.
    let give = |value: f64| block("zonk_return_value", "give", "", &slot("VALUE", &num(value)));
    let returns = block(
        "zonk_if_else",
        "old",
        "",
        &[
            slot("CONDITION", &truth(true)),
            slot("DO", &give(1.0)),
            slot("ELSE", &give(2.0)),
        ]
        .join(","),
    );
    assert!(Program::read(&function_with(&[returns]), &catalog()).is_ok());
}
