//! "ask" and "ask for a number": a stack waits for an answer typed in the console.

use std::collections::BTreeSet;

use zonk_errors::Problem as _;

use zonk_engine::{
    BlockError, Doing, Next, Program, Question, Report,
    testing::{
        Bench, block, block_error, catalog, number, project, slot, when_started_as, with_next,
    },
};

use crate::blocks::{around, long_text, print};

fn text(words: &str) -> String {
    block("zonk_text", "t", &format!(r#""TEXT":{words:?}"#), "")
}

fn ask(id: &str, question: &str) -> String {
    block("zonk_ask", id, "", &slot("QUESTION", &text(question)))
}

fn ask_number(id: &str, question: &str) -> String {
    block(
        "zonk_ask_number",
        id,
        "",
        &slot("QUESTION", &text(question)),
    )
}

fn log(value: &str) -> String {
    block("zonk_log", "log", "", &slot("TEXT", value))
}

fn wait(seconds: f64) -> String {
    block("zonk_wait", "wait", "", &number("SECONDS", seconds))
}

fn join(left: &str, right: &str) -> String {
    let inputs = format!("{},{}", slot("A", left), slot("B", right));
    block("zonk_join", "join", "", &inputs)
}

fn plus_one(value: &str) -> String {
    let inputs = format!("{},{}", slot("A", value), number("B", 1.0));
    block("zonk_math", "plus", r#""OP":"plus""#, &inputs)
}

fn question(words: &str, number: bool) -> Option<Question> {
    Some(Question {
        text: words.into(),
        number,
    })
}

#[test]
fn ask_prints_the_question_waits_and_gives_the_answer_as_a_string() {
    let stack = when_started_as(
        "top",
        &[log(&join(&text("Hi "), &ask("a", "What's your name?")))],
    );
    let mut bench = Bench::new(&[stack]);
    assert_eq!(bench.until(5_000), Next::Asking);
    assert_eq!(bench.console(), ["What's your name?"]);
    let inside = bench.run.inside();
    assert_eq!(inside.asking, question("What's your name?", false));
    assert_eq!(inside.stacks[0].doing, Doing::Asking);
    assert_eq!(inside.stacks[0].block.as_deref(), Some("a"));
    assert!(bench.run.busy_blocks().contains("a"));

    bench.answer_at(5_000, "Sam");
    assert_eq!(bench.until(10_000), Next::Finished);
    // The answer shows in the console under the question, as it would in a terminal.
    assert_eq!(bench.console(), ["What's your name?", "Sam"]);
    assert_eq!(bench.lines(), ["Hi Sam"]);
    assert_eq!(bench.run.inside().asking, None);
    assert_eq!(bench.problems(), Vec::<String>::new());
}

#[test]
fn ask_for_a_number_asks_again_until_it_gets_one() {
    let stack = when_started_as(
        "top",
        &[log(&plus_one(&ask_number("a", "How old are you?")))],
    );
    let mut bench = Bench::new(&[stack]);
    assert_eq!(bench.until(100), Next::Asking);
    assert_eq!(
        bench.run.inside().asking,
        question("How old are you?", true)
    );

    bench.answer_at(100, "ten");
    assert_eq!(bench.until(200), Next::Asking);
    let nudge = BlockError::AnswerNotANumber { text: "ten".into() }.message();
    assert_eq!(bench.console(), ["How old are you?", "ten", nudge.as_str()]);
    assert_eq!(
        bench.run.inside().asking,
        question("How old are you?", true)
    );

    // Spaces around it are fine, as for "as a number".
    bench.answer_at(200, " 10 ");
    assert_eq!(bench.until(300), Next::Finished);
    assert_eq!(bench.lines(), ["11"]);
}

#[test]
fn the_other_stacks_keep_going_while_one_waits() {
    let asks = when_started_as("top", &[log(&ask("a", "Ready?"))]);
    let ticks = when_started_as("other", &[wait(1.0), log(&text("tick"))]);
    let mut bench = Bench::new(&[asks, ticks]);
    assert_eq!(bench.until(5_000), Next::Asking);
    assert_eq!(bench.lines(), ["tick"]);
}

#[test]
fn questions_are_answered_in_the_order_they_were_asked() {
    let first = when_started_as("one", &[log(&ask("a", "First?"))]);
    let second = when_started_as("two", &[wait(0.5), log(&ask("b", "Second?"))]);
    let mut bench = Bench::new(&[second, first]);
    assert_eq!(bench.until(1_000), Next::Asking);
    assert_eq!(bench.console(), ["First?", "Second?"]);
    assert_eq!(bench.run.inside().asking, question("First?", false));
    bench.answer_at(1_000, "1");
    assert_eq!(bench.until(1_100), Next::Asking);
    assert_eq!(bench.run.inside().asking, question("Second?", false));
    bench.answer_at(1_100, "2");
    assert_eq!(bench.until(1_200), Next::Finished);
    assert_eq!(bench.lines(), ["1", "2"]);
}

#[test]
fn an_answer_when_nothing_asks_is_left_out_and_stop_ends_the_wait() {
    let mut bench = Bench::new(&[when_started_as("top", &[wait(1.0), log(&ask("a", "Now?"))])]);
    bench.answer_at(0, "too soon");
    assert_eq!(bench.until(2_000), Next::Asking);
    assert_eq!(bench.console(), ["Now?"]);
    bench.stop();
    assert_eq!(bench.run.inside().asking, None);
    bench.answer_at(2_000, "too late");
    assert_eq!(bench.console(), ["Now?"]);
}

#[test]
fn a_long_question_or_answer_is_cut_to_one_console_line() {
    let question = block(
        "zonk_ask",
        "a",
        "",
        &slot("QUESTION", &long_text(&"a".repeat(250))),
    );
    let mut bench = Bench::new(&[when_started_as("top", &[log(&question)])]);
    assert_eq!(bench.until(100), Next::Asking);
    bench.answer_at(100, &"b".repeat(250));
    assert_eq!(bench.until(200), Next::Finished);
    let lengths: Vec<usize> = bench.console().iter().map(|line| line.len()).collect();
    assert_eq!(lengths, [200, 200]);
    assert_eq!(bench.lines()[0].len(), 200);
}

/// A stack that prints as fast as it can, so the console's prints for each second run out in
/// its first half.
fn noisy() -> String {
    when_started_as(
        "noisy",
        &[around("zonk_forever", &[print("x"), wait(0.01)])],
    )
}

fn skipped(bench: &Bench, before: u128) -> usize {
    let reports = bench.reports.iter();
    reports
        .filter(|(at, report)| *at < before && *report == Report::PrintsSkipped)
        .count()
}

#[test]
fn a_question_is_printed_even_when_the_seconds_prints_are_used_up() {
    let asks = when_started_as("top", &[wait(0.7), log(&ask("a", "Name?"))]);
    let mut bench = Bench::new(&[noisy(), asks]);
    bench.until(900);
    assert_eq!(
        skipped(&bench, 700),
        1,
        "the prints ran out before the question"
    );
    assert_eq!(bench.printed().last(), Some(&"Name?"));
    let inside = bench.run.inside();
    assert_eq!(inside.asking, question("Name?", false));
    let top = inside
        .stacks
        .iter()
        .find(|stack| stack.block.as_deref() == Some("a"));
    assert_eq!(top.map(|stack| stack.doing), Some(Doing::Asking));

    bench.answer_at(900, "Sam");
    bench.until(1_100);
    assert!(bench.lines().contains(&"Sam"));
}

#[test]
fn a_question_printed_past_the_seconds_prints_is_still_cut_to_one_console_line() {
    let long = block(
        "zonk_ask",
        "a",
        "",
        &slot("QUESTION", &long_text(&"a".repeat(250))),
    );
    let asks = when_started_as("top", &[wait(0.7), log(&long)]);
    let mut bench = Bench::new(&[noisy(), asks]);
    bench.until(900);
    let last = bench.printed().last().map(|line| line.len());
    assert_eq!(last, Some(200));
    assert_eq!(bench.run.inside().asking, question(&"a".repeat(200), false));
}

#[test]
fn prints_after_a_question_in_the_same_second_are_still_left_out() {
    let asks = when_started_as("top", &[wait(0.7), log(&ask("a", "Name?"))]);
    let mut bench = Bench::new(&[noisy(), asks]);
    bench.until(999);
    let printed = bench.printed();
    assert_eq!(printed.len(), 51, "50 prints and the question");
    assert_eq!(printed.last(), Some(&"Name?"));
    assert_eq!(
        skipped(&bench, 1_000),
        1,
        "said once that some were left out"
    );
    // The next second prints again.
    bench.until(1_100);
    assert_eq!(bench.printed().last(), Some(&"x"));
}

#[test]
fn the_nudge_for_a_number_is_printed_even_when_the_seconds_prints_are_used_up() {
    let asks = when_started_as(
        "top",
        &[wait(0.7), log(&plus_one(&ask_number("a", "Age?")))],
    );
    let mut bench = Bench::new(&[noisy(), asks]);
    bench.until(800);
    bench.answer_at(800, "ten");
    bench.until(900);
    let nudge = BlockError::AnswerNotANumber { text: "ten".into() }.message();
    assert_eq!(bench.printed().last(), Some(&nudge.as_str()));
    assert_eq!(bench.run.inside().asking, question("Age?", true));
}

#[test]
fn a_stack_started_again_asks_again() {
    let asks = with_next(
        &block("zonk_when_received", "got", r#""MESSAGE":{"id":"go"}"#, ""),
        &[log(&ask("a", "Again?"))],
    );
    let send = block("zonk_broadcast", "send", r#""MESSAGE":{"id":"go"}"#, "");
    let starts = when_started_as("top", &[send.clone(), wait(1.0), send]);
    let mut bench = Bench::new(&[starts, asks]);
    assert_eq!(bench.until(2_000), Next::Asking);
    assert_eq!(bench.console(), ["Again?", "Again?"]);
    bench.answer_at(2_000, "yes");
    assert_eq!(bench.until(2_100), Next::Finished);
    assert_eq!(bench.lines(), ["yes"]);
}

#[test]
fn an_answer_goes_in_while_the_debugger_has_paused() {
    let asks = when_started_as("top", &[log(&ask("a", "Name?"))]);
    let other = when_started_as("other", &[wait(1.0), log(&text("after"))]);
    let mut bench = Bench::new(&[asks, other]);
    bench
        .run
        .set_breakpoints(BTreeSet::from(["wait".to_owned()]));
    // One stack asks and the other pauses at its breakpoint, so nothing can happen by itself.
    assert_eq!(bench.until(100), Next::Paused);
    assert_eq!(bench.run.inside().asking, question("Name?", false));
    bench.answer_at(100, "Sam");
    // The stack that asked finishes the block it was in, and the other is still paused.
    assert_eq!(bench.until(200), Next::Paused);
    assert_eq!(bench.lines(), ["Sam"]);
    assert_eq!(bench.run.next_block().as_deref(), Some("wait"));
    bench.run.keep_going();
    bench.wake_at(200);
    assert_eq!(bench.until(5_000), Next::Finished);
    assert_eq!(bench.lines(), ["Sam", "after"]);
}

#[test]
fn the_question_must_be_a_string_and_the_answer_has_its_type() {
    let problem = |blocks: &[String]| {
        let error = Program::read(&project(&[when_started_as("top", blocks)]), &catalog());
        error
            .map(|_| ())
            .map_err(|problem| block_error(&problem.error))
    };
    let asked = block("zonk_ask", "a", "", &number("QUESTION", 7.0));
    assert!(matches!(
        problem(&[log(&asked)]),
        Err(BlockError::WrongType { .. })
    ));
    // A string answer doesn't fit a number slot, and a number answer doesn't fit a string's.
    assert!(matches!(
        problem(&[log(&plus_one(&ask("a", "?")))]),
        Err(BlockError::WrongType { .. })
    ));
    assert!(matches!(
        problem(&[log(&join(&text("x"), &ask_number("a", "?")))]),
        Err(BlockError::WrongType { .. })
    ));
    assert_eq!(
        problem(&[log(&block("zonk_ask", "a", "", ""))]),
        Err(BlockError::EmptySlot)
    );
}

/// A block that splits what another block gives at each comma.
fn split_at_commas(text: &str) -> String {
    let comma = block("zonk_text", "comma", r#""TEXT":",""#, "");
    let inputs = format!("{},{}", slot("TEXT", text), slot("BY", &comma));
    block("zonk_split", "split", "", &inputs)
}

/// Runs a stack that logs what `value` gives, answering each question in turn, and gives back
/// the console and the log.
fn answered_in_turn(value: &str, answers: &[&str]) -> (Vec<String>, Vec<String>) {
    let mut bench = Bench::new(&[when_started_as("top", &[log(value)])]);
    let mut millis = 0;
    for answer in answers {
        millis += 100;
        assert_eq!(bench.until(millis), Next::Asking);
        bench.answer_at(millis, answer);
    }
    assert_eq!(bench.until(millis + 100), Next::Finished);
    let owned = |lines: Vec<&str>| lines.into_iter().map(str::to_owned).collect();
    (owned(bench.console()), owned(bench.lines()))
}

#[test]
fn position_of_works_out_its_item_before_its_list() {
    let inputs = format!(
        "{},{}",
        slot("ITEM", &ask("item", "Which?")),
        slot("LIST", &split_at_commas(&ask("list", "Which list?")))
    );
    let position = block("zonk_list_position", "position", "", &inputs);
    let (console, lines) = answered_in_turn(&position, &["b", "a,b,c"]);
    assert_eq!(console, ["Which?", "b", "Which list?", "a,b,c"]);
    // Positions count from 0.
    assert_eq!(lines, ["1"]);
}

#[test]
fn join_with_works_out_its_list_before_its_string() {
    let inputs = format!(
        "{},{}",
        slot("LIST", &split_at_commas(&ask("list", "Which list?"))),
        slot("WITH", &ask("with", "Between them?"))
    );
    let joined = block("zonk_list_to_string", "joined", "", &inputs);
    let (console, lines) = answered_in_turn(&joined, &["a,b", " and "]);
    assert_eq!(console, ["Which list?", "a,b", "Between them?", " and "]);
    assert_eq!(lines, ["a and b"]);
}
