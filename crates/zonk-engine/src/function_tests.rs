//! Functions: making them, using them, inputs, return, and the debugger inside them.

use std::collections::BTreeSet;

use zonk_errors::ZonkError;

use crate::{
    program::Program,
    run::{Call, Doing, Next},
    testing::{Bench, block, catalog, number, project, slot, with_next},
    value::Value,
};

/// A function for the project's list: its ID and name, its inputs as `(id, type)`, and what it
/// gives back. Each input's name is its ID.
fn function(id: &str, inputs: &[(&str, &str)], gives: Option<&str>) -> String {
    let inputs: Vec<_> = inputs
        .iter()
        .map(|(input, kind)| format!(r#"{{"id":"{input}","name":"{input}","type":"{kind}"}}"#))
        .collect();
    let gives = gives.map_or("null".to_owned(), |kind| format!(r#""{kind}""#));
    format!(
        r#"{{"id":"{id}","name":"{id}","inputs":[{}],"gives":{gives}}}"#,
        inputs.join(",")
    )
}

/// A project with these functions and stacks, and number variables `n` and `m`.
fn text(functions: &[String], stacks: &[String]) -> String {
    project(stacks).replacen(
        '{',
        &format!(
            r#"{{"zonk_functions":[{}],"variables":[{{"id":"n","name":"n","type":"Number"}},{{"id":"m","name":"m","type":"Number"}}],"#,
            functions.join(",")
        ),
        1,
    )
}

fn bench(functions: &[String], stacks: &[String]) -> Bench {
    Bench::from_text(&text(functions, stacks))
}

fn problem(functions: &[String], stacks: &[String]) -> (ZonkError, Option<String>) {
    let problem = Program::read(&text(functions, stacks), &catalog()).unwrap_err();
    (problem.error, problem.block)
}

fn when_started(blocks: &[String]) -> String {
    with_next(&block("zonk_when_started", "started", "", ""), blocks)
}

/// The function block for a function, with its blocks under it.
fn define(function: &str, blocks: &[String]) -> String {
    let fields = format!(r#""FUNCTION":"{function}""#);
    with_next(
        &block("zonk_function", &format!("def_{function}"), &fields, ""),
        blocks,
    )
}

/// A block that uses a function, with each input's slot and what is in it.
fn call(kind: &str, id: &str, function: &str, inputs: &[(&str, String)]) -> String {
    let slots: Vec<_> = inputs
        .iter()
        .map(|(input, inside)| slot(&format!("IN_{input}"), inside))
        .collect();
    block(
        kind,
        id,
        &format!(r#""FUNCTION":"{function}""#),
        &slots.join(","),
    )
}

fn run(id: &str, function: &str, inputs: &[(&str, String)]) -> String {
    call("zonk_call", id, function, inputs)
}

fn value(id: &str, function: &str, inputs: &[(&str, String)]) -> String {
    call("zonk_call_value", id, function, inputs)
}

fn input(id: &str, name: &str) -> String {
    block("zonk_input", id, &format!(r#""INPUT":"{name}""#), "")
}

fn set_input(id: &str, name: &str, inside: &str) -> String {
    let fields = format!(r#""INPUT":"{name}""#);
    block("zonk_set_input", id, &fields, &slot("VALUE", inside))
}

fn change_input(id: &str, name: &str, by: f64) -> String {
    let fields = format!(r#""INPUT":"{name}""#);
    block("zonk_change_input", id, &fields, &number("DELTA", by))
}

fn give_back(id: &str, inside: &str) -> String {
    block("zonk_return_value", id, "", &slot("VALUE", inside))
}

fn give_back_nothing(id: &str) -> String {
    block("zonk_return", id, "", "")
}

fn num(value: f64) -> String {
    block("zonk_number", "num", &format!(r#""NUM":{value}"#), "")
}

fn words(text: &str) -> String {
    block("zonk_text", "words", &format!(r#""TEXT":"{text}""#), "")
}

fn log(id: &str, inside: &str) -> String {
    block("zonk_log", id, "", &slot("TEXT", inside))
}

fn variable(name: &str) -> String {
    block(
        "variables_get",
        "get",
        &format!(r#""VAR":{{"id":"{name}"}}"#),
        "",
    )
}

fn set(name: &str, inside: &str) -> String {
    let fields = format!(r#""VAR":{{"id":"{name}"}}"#);
    block("variables_set", "set", &fields, &slot("VALUE", inside))
}

fn math(op: &str, left: &str, right: &str) -> String {
    let inputs = format!("{},{}", slot("A", left), slot("B", right));
    block("zonk_math", "math", &format!(r#""OP":"{op}""#), &inputs)
}

fn compare(op: &str, left: &str, right: &str) -> String {
    let inputs = format!("{},{}", slot("A", left), slot("B", right));
    block(
        "zonk_compare",
        "compare",
        &format!(r#""OP":"{op}""#),
        &inputs,
    )
}

fn if_else(condition: &str, then: &[String], otherwise: &[String]) -> String {
    let mut slots = vec![slot("CONDITION", condition)];
    if let Some((first, rest)) = then.split_first() {
        slots.push(slot("DO", &with_next(first, rest)));
    }
    if let Some((first, rest)) = otherwise.split_first() {
        slots.push(slot("ELSE", &with_next(first, rest)));
    }
    block("zonk_if_else", "if_else", "", &slots.join(","))
}

fn around(kind: &str, id: &str, inputs: &str, blocks: &[String]) -> String {
    let (first, rest) = blocks.split_first().unwrap();
    let inside = slot("DO", &with_next(first, rest));
    let inputs = if inputs.is_empty() {
        inside
    } else {
        format!("{inputs},{inside}")
    };
    block(kind, id, "", &inputs)
}

fn repeat(id: &str, times: f64, blocks: &[String]) -> String {
    around("zonk_repeat", id, &number("TIMES", times), blocks)
}

fn wait(id: &str, seconds: f64) -> String {
    block("zonk_wait", id, "", &number("SECONDS", seconds))
}

fn stop(what: &str) -> String {
    block("zonk_stop", "stop", &format!(r#""WHAT":"{what}""#), "")
}

fn light(id: &str, socket: &str) -> String {
    let fields = format!(r#""SOCKET":"{socket}","STATE":"on""#);
    block("mod:led_button:set_light", id, &fields, "")
}

/// What a finished project logged, with no problems.
fn logged(functions: &[String], stacks: &[String]) -> Vec<String> {
    let mut bench = bench(functions, stacks);
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.problems(), Vec::<String>::new());
    bench.lines().into_iter().map(String::from).collect()
}

fn blink() -> String {
    function("blink", &[], None)
}

#[test]
fn a_stack_waits_while_its_function_runs() {
    let functions = [blink()];
    let lines = logged(
        &functions,
        &[
            when_started(&[
                log("a", &words("before")),
                run("c", "blink", &[]),
                log("b", &words("after")),
            ]),
            define("blink", &[log("i", &words("inside")), wait("w", 0.1)]),
        ],
    );
    assert_eq!(lines, ["before", "inside", "after"]);
}

#[test]
fn an_input_is_a_copy_the_function_can_change() {
    let functions = [function("twice", &[("x", "Number")], None)];
    let lines = logged(
        &functions,
        &[
            when_started(&[
                set("n", &num(5.0)),
                run("c", "twice", &[("x", variable("n"))]),
                log("after", &variable("n")),
            ]),
            define(
                "twice",
                &[
                    log("first", &input("i", "x")),
                    set_input("s", "x", &math("times", &input("i2", "x"), &num(2.0))),
                    log("doubled", &input("i3", "x")),
                    change_input("ch", "x", -1.0),
                    log("less", &input("i4", "x")),
                ],
            ),
        ],
    );
    assert_eq!(lines, ["5", "10", "9", "5"], "n stays 5");
}

#[test]
fn a_function_gives_back_its_answer_in_a_space() {
    let functions = [function(
        "average",
        &[("a", "Number"), ("b", "Number")],
        Some("Number"),
    )];
    let half = math(
        "divide",
        &math("plus", &input("ia", "a"), &input("ib", "b")),
        &num(2.0),
    );
    let lines = logged(
        &functions,
        &[
            when_started(&[log(
                "l",
                &math(
                    "plus",
                    &num(100.0),
                    &value("c", "average", &[("a", num(3.0)), ("b", num(4.0))]),
                ),
            )]),
            define("average", &[give_back("r", &half)]),
        ],
    );
    assert_eq!(lines, ["103.5"]);
}

#[test]
fn return_ends_a_function_early_even_inside_repeats() {
    let functions = [blink(), function("first", &[], Some("String"))];
    let lines = logged(
        &functions,
        &[
            when_started(&[repeat(
                "outer",
                3.0,
                &[run("c", "blink", &[]), log("v", &value("cv", "first", &[]))],
            )]),
            define(
                "blink",
                &[repeat(
                    "inner",
                    5.0,
                    &[log("i", &words("once")), give_back_nothing("r")],
                )],
            ),
            define(
                "first",
                &[
                    repeat(
                        "inner2",
                        9.0,
                        &[
                            give_back("r2", &words("got it")),
                            log("never", &words("no")),
                        ],
                    ),
                    give_back("r3", &words("not here")),
                ],
            ),
        ],
    );
    assert_eq!(lines, ["once", "got it"].repeat(3));
}

#[test]
fn a_function_can_use_itself() {
    let functions = [function("factorial", &[("k", "Number")], Some("Number"))];
    let smaller = value(
        "again",
        "factorial",
        &[("k", math("minus", &input("i2", "k"), &num(1.0)))],
    );
    let lines = logged(
        &functions,
        &[
            when_started(&[log("l", &value("c", "factorial", &[("k", num(5.0))]))]),
            define(
                "factorial",
                &[if_else(
                    &compare("less_or_equal", &input("i", "k"), &num(1.0)),
                    &[give_back("one", &num(1.0))],
                    &[give_back("r", &math("times", &input("i3", "k"), &smaller))],
                )],
            ),
        ],
    );
    assert_eq!(lines, ["120"]);
}

#[test]
fn going_too_deep_stops_only_that_stack() {
    let functions = [blink()];
    let mut bench = bench(
        &functions,
        &[
            when_started(&[run("c", "blink", &[])]),
            define("blink", &[run("again", "blink", &[])]),
            when_started(&[wait("w", 0.5), log("l", &words("still here"))]),
        ],
    );
    assert_eq!(bench.until(5_000), Next::Finished);
    assert_eq!(bench.problems(), ["0 again too_deep"]);
    assert_eq!(bench.lines(), ["still here"]);
    assert_eq!(
        ZonkError::TooDeep { most: 100 }.to_string(),
        "too_deep most=100"
    );
}

#[test]
fn two_stacks_use_one_function_each_with_its_own_inputs() {
    let functions = [function("say", &[("what", "String")], None)];
    let lines = logged(
        &functions,
        &[
            when_started(&[run("c1", "say", &[("what", words("one"))])]),
            when_started(&[run("c2", "say", &[("what", words("two"))])]),
            define(
                "say",
                &[
                    log("a", &input("i", "what")),
                    wait("w", 0.1),
                    log("b", &input("i2", "what")),
                ],
            ),
        ],
    );
    assert_eq!(lines, ["one", "two", "one", "two"]);
}

#[test]
fn functions_use_other_functions() {
    let functions = [
        function("outer", &[("x", "Number")], Some("Number")),
        function("inner", &[("x", "Number")], Some("Number")),
    ];
    let lines = logged(
        &functions,
        &[
            when_started(&[log("l", &value("c", "outer", &[("x", num(2.0))]))]),
            define(
                "outer",
                &[give_back(
                    "r",
                    &math(
                        "plus",
                        &input("ox", "x"),
                        &value("ci", "inner", &[("x", num(10.0))]),
                    ),
                )],
            ),
            define(
                "inner",
                &[give_back(
                    "r2",
                    &math("times", &input("ix", "x"), &num(3.0)),
                )],
            ),
        ],
    );
    assert_eq!(lines, ["32"], "each function sees its own x");
}

#[test]
fn using_a_function_only_for_what_it_does_throws_its_answer_away() {
    let functions = [function("noisy", &[], Some("Number"))];
    let lines = logged(
        &functions,
        &[
            when_started(&[
                repeat("r", 3.0, &[run("c", "noisy", &[])]),
                log("done", &words("done")),
            ]),
            define(
                "noisy",
                &[log("i", &words("hi")), give_back("g", &num(7.0))],
            ),
        ],
    );
    assert_eq!(lines, ["hi", "hi", "hi", "done"]);
}

#[test]
fn stop_this_script_inside_a_function_stops_the_whole_stack() {
    let functions = [blink()];
    let lines = logged(
        &functions,
        &[
            when_started(&[run("c", "blink", &[]), log("after", &words("after"))]),
            define("blink", &[log("i", &words("inside")), stop("this")]),
        ],
    );
    assert_eq!(lines, ["inside"]);
}

#[test]
fn only_the_sockets_of_functions_something_uses_are_leased() {
    let functions = [blink(), function("unused", &[], None)];
    let program = Program::read(
        &text(
            &functions,
            &[
                when_started(&[run("c", "blink", &[])]),
                define("blink", &[light("l", "D16")]),
                define(
                    "unused",
                    &[light("l2", "D18"), block("nonsense", "x", "", "")],
                ),
            ],
        ),
        &catalog(),
    )
    .unwrap();
    let sockets: Vec<_> = program
        .devices
        .iter()
        .map(|device| &device.socket)
        .collect();
    assert_eq!(sockets, ["D16"]);
}

#[test]
fn mistakes_with_functions_are_found_before_anything_runs() {
    let say = || function("say", &[("what", "String")], None);
    let average = || function("average", &[("a", "Number")], Some("Number"));
    let error = |error: ZonkError, block: &str| (error, Some(block.to_owned()));

    // A function the project doesn't list.
    assert_eq!(
        problem(&[], &[when_started(&[run("c", "blink", &[])])]),
        error(ZonkError::UnknownFunction, "c")
    );
    // A function with no function block, or two.
    let no_blocks = ZonkError::FunctionHasNoBlocks {
        function: "blink".into(),
    };
    assert_eq!(
        problem(&[blink()], &[when_started(&[run("c", "blink", &[])])]),
        error(no_blocks, "c")
    );
    let twice = ZonkError::FunctionTwice {
        function: "blink".into(),
    };
    let second = block("zonk_function", "second", r#""FUNCTION":"blink""#, "");
    assert_eq!(
        problem(
            &[blink()],
            &[
                when_started(&[run("c", "blink", &[])]),
                define("blink", &[]),
                second
            ]
        ),
        error(twice, "second")
    );
    // An input outside its function, or in another function.
    let outside = ZonkError::InputOutside {
        input: "what".into(),
        function: "say".into(),
    };
    assert_eq!(
        problem(&[say()], &[when_started(&[log("l", &input("i", "what"))])]),
        error(outside.clone(), "i")
    );
    assert_eq!(
        problem(
            &[say(), blink()],
            &[
                when_started(&[run("c", "blink", &[])]),
                define("blink", &[set_input("s", "what", &words("hi"))]),
            ]
        ),
        error(outside, "s")
    );
    // An input that no function has.
    assert_eq!(
        problem(&[say()], &[when_started(&[log("l", &input("i", "gone"))])]),
        error(
            ZonkError::UnknownChoice {
                choice: "gone".into()
            },
            "i"
        )
    );
    // Return outside a function, or of the wrong kind.
    assert_eq!(
        problem(&[], &[when_started(&[give_back_nothing("r")])]),
        error(ZonkError::ReturnOutside, "r")
    );
    let has_value = ZonkError::ReturnHasValue {
        function: "blink".into(),
    };
    assert_eq!(
        problem(
            &[blink()],
            &[
                when_started(&[run("c", "blink", &[])]),
                define("blink", &[give_back("r", &num(1.0))]),
            ]
        ),
        error(has_value, "r")
    );
    let needs_value = ZonkError::ReturnNeedsValue {
        function: "average".into(),
        kind: "number".into(),
    };
    let use_average = || when_started(&[log("l", &value("c", "average", &[("a", num(1.0))]))]);
    assert_eq!(
        problem(
            &[average()],
            &[use_average(), define("average", &[give_back_nothing("r")])]
        ),
        error(needs_value, "r")
    );
    // The wrong type to give back, or to put in.
    let wrong = |needs: &str, found: &str| ZonkError::WrongType {
        needs: needs.into(),
        found: found.into(),
    };
    assert_eq!(
        problem(
            &[average()],
            &[
                use_average(),
                define("average", &[give_back("r", &words("x"))])
            ]
        ),
        error(wrong("number", "string"), "words")
    );
    assert_eq!(
        problem(
            &[say()],
            &[when_started(&[run("c", "say", &[("what", num(1.0))])])]
        ),
        error(wrong("string", "number"), "num")
    );
    assert_eq!(
        problem(&[say()], &[when_started(&[run("c", "say", &[])])]),
        error(ZonkError::EmptySlot, "c")
    );
    // A function that gives nothing back, in a space.
    assert_eq!(
        problem(
            &[blink()],
            &[when_started(&[log("l", &value("c", "blink", &[]))])]
        ),
        error(
            ZonkError::GivesNothing {
                function: "blink".into()
            },
            "c"
        )
    );
    // Changing a string input by an amount.
    let change = ZonkError::ChangeNotNumber {
        variable: "what".into(),
        kind: "string".into(),
    };
    assert_eq!(
        problem(
            &[say()],
            &[
                when_started(&[run("c", "say", &[("what", words("x"))])]),
                define("say", &[change_input("ch", "what", 1.0)]),
            ]
        ),
        error(change, "ch")
    );
}

#[test]
fn a_function_that_gives_something_back_must_always_return() {
    let average = || function("average", &[], Some("Number"));
    let missing = || ZonkError::MissingReturn {
        function: "average".into(),
        kind: "number".into(),
    };
    let check = |blocks: &[String]| {
        Program::read(
            &text(
                &[average()],
                &[
                    when_started(&[log("l", &value("c", "average", &[]))]),
                    define("average", blocks),
                ],
            ),
            &catalog(),
        )
        .map(|_| ())
        .map_err(|problem| (problem.error, problem.block))
    };
    let yes = block("zonk_boolean", "yes", r#""BOOL":"true""#, "");
    let at_define = Err((missing(), Some("def_average".into())));
    assert_eq!(check(&[]), at_define);
    assert_eq!(check(&[log("l2", &num(1.0))]), at_define);
    let only_if = around(
        "zonk_if",
        "if",
        &slot("CONDITION", &yes),
        &[give_back("r", &num(1.0))],
    );
    assert_eq!(check(std::slice::from_ref(&only_if)), at_define);
    assert_eq!(
        check(&[if_else(
            &yes,
            &[give_back("r", &num(1.0))],
            &[log("l3", &num(2.0))]
        )]),
        at_define
    );
    assert_eq!(
        check(&[repeat("rep", 2.0, &[give_back("r", &num(1.0))])]),
        at_define
    );
    assert_eq!(check(&[stop("others")]), at_define);
    // Every way that never reaches the end.
    assert_eq!(check(&[give_back("r", &num(1.0))]), Ok(()));
    assert_eq!(check(&[only_if, give_back("r", &num(1.0))]), Ok(()));
    assert_eq!(
        check(&[if_else(&yes, &[give_back("r", &num(1.0))], &[stop("this")])]),
        Ok(())
    );
    assert_eq!(
        check(&[around("zonk_forever", "f", "", &[wait("w", 1.0)])]),
        Ok(())
    );
    assert_eq!(check(&[stop("all")]), Ok(()));
    // A forever that "stop this loop" can leave reaches what is under it.
    let leave = around("zonk_if", "if2", &slot("CONDITION", &yes), &[stop("loop")]);
    assert_eq!(
        check(&[around("zonk_forever", "f", "", &[leave])]),
        at_define
    );
    assert_eq!(
        check(&[
            around("zonk_forever", "f", "", &[stop("loop")]),
            give_back("r", &num(1.0))
        ]),
        Ok(())
    );
    // One in a loop inside the forever leaves only that loop.
    let inner = repeat("rep", 2.0, &[stop("loop")]);
    assert_eq!(
        check(&[around("zonk_forever", "f", "", &[inner, wait("w", 1.0)])]),
        Ok(())
    );
}

#[test]
fn stop_this_loop_doesnt_reach_out_of_a_function() {
    // The loop is around the block that uses the function, not around the function's blocks.
    assert_eq!(
        problem(
            &[blink()],
            &[
                when_started(&[repeat("rep", 2.0, &[run("c", "blink", &[])])]),
                define("blink", &[stop("loop")]),
            ]
        ),
        (ZonkError::StopLoopOutside, Some("stop".to_owned()))
    );
    // A loop inside the function is fine, and it goes on to the function's next block.
    let lines = logged(
        &[blink()],
        &[
            when_started(&[run("c", "blink", &[]), log("after", &num(2.0))]),
            define(
                "blink",
                &[
                    around("zonk_forever", "f", "", &[stop("loop")]),
                    log("in", &num(1.0)),
                ],
            ),
        ],
    );
    assert_eq!(lines, ["1", "2"]);
}

#[test]
fn a_function_that_reaches_its_end_still_gives_back_a_value() {
    // A project edited by hand could skip the check. The answer is the type's starting value.
    let mut program = Program::read(
        &text(
            &[function("seven", &[], Some("Number"))],
            &[
                when_started(&[log("l", &value("c", "seven", &[]))]),
                define("seven", &[give_back("r", &num(7.0))]),
            ],
        ),
        &catalog(),
    )
    .unwrap();
    // Leave out the return: the function's first step becomes its last.
    let last = program
        .steps
        .iter()
        .rposition(|step| step.does == crate::program::Does::Return { value: false })
        .unwrap();
    program.functions[0].first_step = last;
    let mut bench = Bench::from_program(program);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.lines(), ["0"]);
}

/// A project to step through: `n` is set, `twice` is used, then `n` is logged.
fn stepping() -> Bench {
    let functions = [
        function("twice", &[("x", "Number")], None),
        function("inner", &[], None),
    ];
    bench(
        &functions,
        &[
            when_started(&[
                set("n", &num(4.0)),
                run("c", "twice", &[("x", variable("n"))]),
                log("after", &variable("n")),
            ]),
            define(
                "twice",
                &[
                    set_input("s", "x", &num(8.0)),
                    run("ci", "inner", &[]),
                    log("in", &input("i", "x")),
                ],
            ),
            define("inner", &[log("deep", &words("deep"))]),
        ],
    )
}

fn next(bench: &Bench) -> Option<String> {
    bench.run.next_block()
}

#[test]
fn step_goes_into_a_function_and_shows_its_call_stack() {
    let mut bench = stepping();
    bench.run.pause();
    assert_eq!(bench.until(0), Next::Paused);
    assert_eq!(next(&bench).as_deref(), Some("set"));
    for (millis, block) in [(1, "c"), (2, "s"), (3, "ci"), (4, "deep")] {
        bench.step_at(millis);
        bench.until(millis);
        assert_eq!(next(&bench).as_deref(), Some(block));
    }
    let inside = bench.run.inside();
    assert_eq!(
        inside.stacks[0].calls,
        [
            Call {
                function: "inner".into(),
                block: "ci".into(),
                inputs: vec![],
            },
            Call {
                function: "twice".into(),
                block: "c".into(),
                inputs: vec![("x".into(), Value::Number(8.0))],
            },
        ]
    );
    assert_eq!(inside.stacks[0].doing, Doing::Paused);
    assert!(inside.can_step_out);
    assert_eq!(
        inside.variables,
        [("n".to_owned(), Value::Number(4.0))],
        "the input is a copy"
    );
}

#[test]
fn step_over_runs_a_function_whole() {
    let mut bench = stepping();
    bench.run.pause();
    bench.until(0);
    bench.step_at(1);
    bench.until(1);
    assert_eq!(next(&bench).as_deref(), Some("c"));
    assert!(!bench.run.can_step_out());
    bench.run.step_over();
    bench.wake_at(2);
    bench.until(2);
    assert_eq!(next(&bench).as_deref(), Some("after"));
    assert_eq!(bench.lines(), ["deep", "8"]);
    assert!(bench.run.inside().stacks[0].calls.is_empty());
}

#[test]
fn step_out_runs_to_the_end_of_the_function() {
    let mut bench = stepping();
    bench.run.pause();
    bench.until(0);
    for millis in 1..=2 {
        bench.step_at(millis);
        bench.until(millis);
    }
    assert_eq!(next(&bench).as_deref(), Some("s"));
    bench.run.step_out();
    bench.wake_at(3);
    bench.until(3);
    assert_eq!(next(&bench).as_deref(), Some("after"));
    assert_eq!(bench.lines(), ["deep", "8"]);
    // Outside a function, Step out does what Step over does.
    bench.run.step_out();
    bench.wake_at(4);
    assert_eq!(bench.until(4), Next::Finished);
    assert_eq!(bench.lines(), ["deep", "8", "4"]);
}

#[test]
fn a_breakpoint_inside_a_function_pauses_step_over() {
    let mut bench = stepping();
    bench
        .run
        .set_breakpoints(BTreeSet::from(["deep".to_owned()]));
    assert_eq!(bench.until(0), Next::Paused);
    assert_eq!(next(&bench).as_deref(), Some("deep"));
    bench.run.step_over();
    bench.wake_at(1);
    bench.until(1);
    assert_eq!(next(&bench).as_deref(), Some("in"), "back in twice");
    bench.run.set_breakpoints(BTreeSet::new());
    bench.run.keep_going();
    bench.wake_at(2);
    assert_eq!(bench.until(2), Next::Finished);
    // A breakpoint on the function block pauses as the function starts.
    let mut bench = stepping();
    bench
        .run
        .set_breakpoints(BTreeSet::from(["def_twice".to_owned()]));
    bench.until(0);
    assert_eq!(next(&bench).as_deref(), Some("def_twice"));
}

#[test]
fn pause_stops_a_function_that_step_over_cannot_leave() {
    let functions = [blink()];
    let mut bench = bench(
        &functions,
        &[
            when_started(&[run("c", "blink", &[])]),
            define(
                "blink",
                &[around("zonk_forever", "f", "", &[wait("w", 0.1)])],
            ),
        ],
    );
    bench.run.pause();
    bench.until(0);
    bench.run.step_over();
    bench.wake_at(1);
    assert!(matches!(bench.until(1_000), Next::At(_)), "still running");
    bench.run.pause();
    assert_eq!(bench.until(2_000), Next::Paused);
    assert_eq!(next(&bench).as_deref(), Some("f"), "the loop's next pass");
}

#[test]
fn a_breakpoint_in_a_function_that_wait_until_uses_pauses_once() {
    let functions = [function("ready", &[], Some("Boolean"))];
    let mut bench = bench(
        &functions,
        &[
            when_started(&[
                block(
                    "zonk_wait_until",
                    "until",
                    "",
                    &slot("CONDITION", &value("c", "ready", &[])),
                ),
                log("done", &words("done")),
            ]),
            define(
                "ready",
                &[give_back(
                    "r",
                    &compare("more", &block("zonk_timer", "timer", "", ""), &num(0.5)),
                )],
            ),
        ],
    );
    bench.run.set_breakpoints(BTreeSet::from(["r".to_owned()]));
    assert_eq!(bench.until(0), Next::Paused);
    assert_eq!(next(&bench).as_deref(), Some("r"));
    bench.run.keep_going();
    bench.wake_at(1);
    assert_eq!(bench.until(2_000), Next::Finished);
    assert_eq!(bench.lines(), ["done"]);
}

#[test]
fn the_block_that_used_a_function_is_busy_until_it_ends() {
    let functions = [blink()];
    let mut bench = bench(
        &functions,
        &[
            when_started(&[run("c", "blink", &[])]),
            define("blink", &[wait("w", 0.5)]),
        ],
    );
    bench.until(0);
    let busy = bench.run.busy_blocks();
    assert!(busy.contains("c") && busy.contains("w"), "{busy:?}");
    assert_eq!(bench.until(1_000), Next::Finished);
    bench.run.busy_blocks();
    assert!(!bench.run.busy_blocks().contains("c"));
}

#[test]
fn a_stack_that_isnt_running_shows_no_calls() {
    let functions = [blink()];
    let mut bench = bench(
        &functions,
        &[
            when_started(&[run("c", "blink", &[])]),
            define("blink", &[wait("w", 0.1)]),
        ],
    );
    bench.until(0);
    assert_eq!(bench.run.inside().stacks[0].calls.len(), 1);
    assert_eq!(bench.until(1_000), Next::Finished);
    assert!(bench.run.inside().stacks[0].calls.is_empty());
}
