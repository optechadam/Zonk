//! The "for" loop: its blocks run once for each item of a list, with a variable set to the item.

use zonk_engine::{
    Next,
    fixtures::{change, log, log_value, repeat, variable},
    testing::{Bench, block, slot, when_started, with_next},
};

use crate::{
    blocks::{blocks_in_order, breakpoints, num, set, with_variables},
    lists::{
        VARIABLES, add, call, count, delete, delete_all, give_back, input, lines, list_of, mistake,
        numbers, numbers_from, run, said, strings, truth, with_function, written,
    },
};

/// A "for" block with the ID `for`.
fn for_in(variable: &str, list: &str, blocks: &[String]) -> String {
    for_as("for", variable, list, blocks)
}

fn for_as(id: &str, variable: &str, list: &str, blocks: &[String]) -> String {
    let fields = format!(r#""VAR":{{"id":"{variable}"}}"#);
    let named = block("variables_get", &format!("{id}-variable"), &fields, "");
    let mut slots = vec![slot("VAR", &named), slot("LIST", list)];
    if let Some((first, rest)) = blocks.split_first() {
        slots.push(slot("DO", &with_next(first, rest)));
    }
    block("zonk_for", id, "", &slots.join(","))
}

fn stop_loop() -> String {
    block("zonk_stop", "stop", r#""WHAT":"loop""#, "")
}

#[test]
fn a_for_runs_once_for_each_item_in_order() {
    assert_eq!(
        written(&[
            for_in(
                "i",
                &numbers(&[3.0, 1.0, 4.0]),
                &[log_value(&variable("i"))]
            ),
            for_in("s", &strings(&["R", "B"]), &[log_value(&variable("s"))]),
            for_in(
                "t",
                &list_of("Boolean", &[truth(true), truth(false)]),
                &[log_value(&variable("t"))]
            ),
            log("done"),
        ]),
        ["3", "1", "4", "R", "B", "true", "false", "done"]
    );
}

#[test]
fn a_for_goes_through_a_list_variable() {
    assert_eq!(
        written(&[
            set("a", &numbers(&[2.0, 5.0])),
            for_in(
                "i",
                &variable("a"),
                &[change("n", 1.0), log_value(&variable("i"))]
            ),
            log_value(&variable("n")),
        ]),
        ["2", "5", "2"]
    );
}

#[test]
fn an_empty_list_runs_zero_times_and_leaves_the_variable_alone() {
    assert_eq!(
        written(&[
            set("i", &num(7.0)),
            for_in("i", &variable("a"), &[log("never")]),
            for_in("i", &numbers(&[]), &[log("never")]),
            for_in("i", &numbers(&[1.0]), &[]),
            log_value(&variable("i")),
        ]),
        ["1"]
    );
    assert_eq!(
        written(&[
            set("i", &num(7.0)),
            for_in("i", &variable("a"), &[log("never")]),
            log_value(&variable("i")),
        ]),
        ["7"]
    );
}

#[test]
fn the_variable_keeps_its_last_value_and_can_be_set_inside() {
    assert_eq!(
        written(&[
            for_in(
                "i",
                &numbers(&[1.0, 2.0, 3.0]),
                &[set("i", &num(50.0)), log_value(&variable("i"))]
            ),
            log_value(&variable("i")),
            for_in("i", &numbers(&[8.0, 9.0]), &[]),
            log_value(&variable("i")),
        ]),
        // Setting it changes it for the rest of that round only, and the loop still ends.
        ["50", "50", "50", "50", "9"]
    );
}

#[test]
fn a_for_walks_the_list_as_it_was_when_the_loop_began() {
    assert_eq!(
        written(&[
            set("a", &numbers(&[1.0, 2.0, 3.0])),
            for_in(
                "i",
                &variable("a"),
                &[add("a", &variable("i")), log_value(&variable("i"))]
            ),
            log_value(&variable("a")),
        ]),
        ["1", "2", "3", "[1, 2, 3, 1, 2, 3]"]
    );
    assert_eq!(
        written(&[
            set("a", &numbers(&[1.0, 2.0, 3.0])),
            for_in(
                "i",
                &variable("a"),
                &[delete_all("a"), log_value(&variable("i"))]
            ),
            log_value(&variable("a")),
        ]),
        ["1", "2", "3", "[]"]
    );
    assert_eq!(
        written(&[
            set("a", &numbers(&[1.0, 2.0, 3.0])),
            for_in(
                "i",
                &variable("a"),
                &[delete("a", 0.0), log_value(&variable("i"))]
            ),
        ]),
        ["1", "2", "3"]
    );
}

#[test]
fn a_for_inside_a_for_keeps_its_own_place() {
    assert_eq!(
        written(&[for_as(
            "outer",
            "i",
            &numbers(&[1.0, 2.0]),
            &[
                for_as(
                    "inner",
                    "s",
                    &strings(&["a", "b"]),
                    &[log_value(&variable("s"))]
                ),
                log_value(&variable("i")),
            ]
        )]),
        ["a", "b", "1", "a", "b", "2"]
    );
    // A repeat inside a for, and a for inside a repeat, each keep their own count.
    assert_eq!(
        written(&[
            for_in(
                "i",
                &numbers(&[1.0, 2.0]),
                &[repeat(2.0, &[log_value(&variable("i"))])]
            ),
            repeat(
                2.0,
                &[for_in("i", &numbers(&[7.0]), &[log_value(&variable("i"))])]
            ),
        ]),
        ["1", "1", "2", "2", "7", "7"]
    );
}

#[test]
fn a_for_counts_with_numbers_from() {
    assert_eq!(
        written(&[
            for_in("i", &count(0.0, 3.0, None), &[log_value(&variable("i"))]),
            for_in("i", &count(3.0, 1.0, None), &[log_value(&variable("i"))]),
            for_in(
                "i",
                &count(0.0, 9.0, Some(4.0)),
                &[log_value(&variable("i"))]
            ),
        ]),
        ["0", "1", "2", "3", "3", "2", "1", "0", "4", "8"]
    );
    // A step that points the wrong way, known only while running, runs zero times.
    let by_n = numbers_from(&num(0.0), &num(10.0), Some(&variable("n")));
    assert_eq!(
        written(&[
            set("n", &num(-1.0)),
            for_in("i", &by_n, &[log("never")]),
            log("done")
        ]),
        ["done"]
    );
}

#[test]
fn a_for_counts_past_a_thousand_without_making_a_list() {
    // As a list, these numbers would be too many: see the test of the cap.
    let far = count(0.0, 5_000.0, None);
    assert_eq!(
        mistake(&[set("a", &far.clone())]),
        "The list can hold 1,000 items at most, so I stopped this stack. Check for a loop that keeps adding to it."
    );
    assert_eq!(
        written(&[
            for_in("i", &far, &[change("n", 1.0)]),
            log_value(&variable("n")),
            log_value(&variable("i")),
        ]),
        ["5001", "5000"]
    );
}

#[test]
fn counting_by_zero_in_a_for_stops_the_stack_at_the_numbers_block() {
    let by_n = numbers_from(&num(0.0), &num(10.0), Some(&variable("n")));
    let mut bench = with_variables(&VARIABLES, &[for_in("i", &by_n, &[log("never")])]);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.problems(), ["0 count count_by_zero"]);
    assert!(bench.lines().is_empty());
}

#[test]
fn stop_this_loop_leaves_a_for_and_only_the_closest_one() {
    assert_eq!(
        written(&[
            for_in(
                "i",
                &numbers(&[1.0, 2.0, 3.0]),
                &[log_value(&variable("i")), stop_loop(), log("never")]
            ),
            log_value(&variable("i")),
        ]),
        ["1", "1"]
    );
    let inner = for_as(
        "inner",
        "s",
        &strings(&["a", "b"]),
        &[log_value(&variable("s")), stop_loop()],
    );
    assert_eq!(
        written(&[
            for_as(
                "outer",
                "i",
                &numbers(&[1.0, 2.0]),
                &[inner, log_value(&variable("i"))]
            ),
            // A repeat after it still counts its own rounds.
            repeat(2.0, &[log("again")]),
        ]),
        ["a", "1", "a", "2", "again", "again"]
    );
    // Leaving a for that is inside a repeat doesn't end the repeat.
    assert_eq!(
        written(&[repeat(
            2.0,
            &[
                for_in("i", &count(1.0, 9.0, None), &[stop_loop()]),
                log("round")
            ]
        )]),
        ["round", "round"]
    );
}

#[test]
fn a_for_works_inside_a_function_and_a_return_ends_it() {
    // The function gives back its input at the first item, from inside the loop, twice.
    let body = [
        for_in(
            "i",
            &input(),
            &[log_value(&variable("i")), give_back(&input())],
        ),
        give_back(&input()),
    ];
    let mut bench = with_function(
        &[
            set("a", &numbers(&[4.0, 5.0])),
            repeat(2.0, &[set("b", &call(&variable("a")))]),
            // A loop after the function still keeps count rightly.
            for_in("i", &variable("b"), &[log_value(&variable("i"))]),
        ],
        &body,
    );
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(said(&bench), Vec::<String>::new());
    assert_eq!(lines(&bench), ["4", "4", "4", "5"]);
}

#[test]
fn two_stacks_each_go_through_their_own_list() {
    let stack = |id: &str, name: &str, list: &str| {
        zonk_engine::testing::when_started_as(
            id,
            &[for_as(id, name, list, &[log_value(&variable(name))])],
        )
    };
    let text = zonk_engine::testing::project(&[
        stack("one", "i", &numbers(&[1.0, 2.0, 3.0])),
        stack("two", "n", &numbers(&[7.0, 8.0, 9.0])),
    ]);
    let mut bench = Bench::from_text(&text);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.lines(), ["1", "7", "2", "8", "3", "9"]);

    // With one variable between them, each still runs once for each of its own items.
    let both = |id: &str, list: &str| {
        zonk_engine::testing::when_started_as(id, &[for_as(id, "i", list, &[change("n", 1.0)])])
    };
    let text = zonk_engine::testing::project(&[
        both("one", &numbers(&[1.0, 2.0, 3.0])),
        both("two", &count(1.0, 4.0, None)),
        when_started(&[crate::blocks::wait(0.1), log_value(&variable("n"))]),
    ]);
    let mut bench = Bench::from_text(&text);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.lines(), ["7"]);
}

#[test]
fn step_pauses_at_the_for_before_each_round() {
    let blocks = [
        for_in("i", &numbers(&[1.0, 2.0]), &[log_value(&variable("i"))]),
        log("done"),
    ];
    let mut bench = crate::blocks::stepping(&[when_started(&blocks)]);
    assert_eq!(
        blocks_in_order(&mut bench, 20),
        ["for", "log", "for", "log", "for", "log"]
    );
    assert_eq!(bench.lines(), ["1", "2", "done"]);
}

#[test]
fn a_breakpoint_on_a_for_or_on_its_numbers_pauses_there() {
    let blocks = [for_in(
        "i",
        &count(1.0, 2.0, None),
        &[log_value(&variable("i"))],
    )];
    for (at, rounds) in [("for", 3), ("count", 1)] {
        let mut bench = Bench::new(&[when_started(&blocks)]);
        bench.run.set_breakpoints(breakpoints(&[at]));
        let mut pauses = 0;
        while bench.until(1_000) == Next::Paused {
            assert_eq!(bench.run.next_block().as_deref(), Some(at));
            pauses += 1;
            bench.run.keep_going();
        }
        assert_eq!(pauses, rounds, "{at}");
        assert_eq!(bench.lines(), ["1", "2"]);
    }
}

#[test]
fn a_for_takes_a_list_from_any_block_that_gives_one() {
    // A list made by a list block from an item of another list.
    let made = list_of("Number", &[crate::lists::item_of(1.0, &variable("a"))]);
    let (lines, said) = run(&[
        set("a", &numbers(&[1.0, 2.0])),
        for_in("i", &made, &[log_value(&variable("i"))]),
    ]);
    assert_eq!((lines, said), (vec!["2".to_owned()], Vec::<String>::new()));
}
