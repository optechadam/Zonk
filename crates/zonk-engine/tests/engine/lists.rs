//! Lists: a variable that holds several values of one type.

use zonk_engine::{
    Listed, MOST_ITEMS, Next, Report,
    fixtures::{log_value, text, variable},
    testing::{Bench, block, project, slot, when_started, with_next},
};

use crate::blocks::{around, num, set, with, with_variables};

/// The variables these tests use: two lists of numbers, one of strings and one of booleans, the
/// numbers `n` and `i`, the string `s` and the boolean `t`.
pub(crate) const VARIABLES: [(&str, &str); 8] = [
    ("a", "ListOfNumber"),
    ("b", "ListOfNumber"),
    ("words", "ListOfString"),
    ("flags", "ListOfBoolean"),
    ("n", "Number"),
    ("i", "Number"),
    ("s", "String"),
    ("t", "Boolean"),
];

/// A list block with these blocks as its items.
pub(crate) fn list_of(kind: &str, items: &[String]) -> String {
    let slots: Vec<String> = items
        .iter()
        .enumerate()
        .map(|(place, item)| slot(&format!("ITEM{place}"), item))
        .collect();
    block(
        "zonk_list",
        "list",
        &format!(r#""TYPE":"{kind}""#),
        &slots.join(","),
    )
}

pub(crate) fn numbers(items: &[f64]) -> String {
    let items: Vec<String> = items.iter().map(|&item| num(item)).collect();
    list_of("Number", &items)
}

pub(crate) fn strings(items: &[&str]) -> String {
    let items: Vec<String> = items.iter().map(|item| text("t", item)).collect();
    list_of("String", &items)
}

pub(crate) fn truth(value: bool) -> String {
    block("zonk_boolean", "bool", &format!(r#""BOOL":"{value}""#), "")
}

/// A block that changes the list variable `list`, with these slots.
fn change_list(kind: &str, list: &str, slots: &[(&str, &str)]) -> String {
    with(kind, kind, &format!(r#""VAR":{{"id":"{list}"}}"#), slots)
}

pub(crate) fn add(list: &str, item: &str) -> String {
    change_list("zonk_list_add", list, &[("ITEM", item)])
}

fn replace(list: &str, position: f64, item: &str) -> String {
    let slots = [("INDEX", num(position)), ("ITEM", item.to_owned())];
    let slots: Vec<(&str, &str)> = slots
        .iter()
        .map(|(name, inside)| (*name, inside.as_str()))
        .collect();
    change_list("zonk_list_replace", list, &slots)
}

pub(crate) fn delete(list: &str, position: f64) -> String {
    change_list("zonk_list_delete", list, &[("INDEX", &num(position))])
}

pub(crate) fn delete_all(list: &str) -> String {
    change_list("zonk_list_clear", list, &[])
}

pub(crate) fn item_of(position: f64, list: &str) -> String {
    with(
        "zonk_list_item",
        "item",
        "",
        &[("INDEX", &num(position)), ("LIST", list)],
    )
}

pub(crate) fn length_of(list: &str) -> String {
    with("zonk_list_length", "length", "", &[("LIST", list)])
}

fn is_empty(list: &str) -> String {
    with("zonk_list_is_empty", "empty", "", &[("LIST", list)])
}

fn contains(list: &str, item: &str) -> String {
    with(
        "zonk_list_contains",
        "contains",
        "",
        &[("LIST", list), ("ITEM", item)],
    )
}

/// What these blocks write in the log, in a project with [`VARIABLES`], and what each problem
/// says.
pub(crate) fn run(blocks: &[String]) -> (Vec<String>, Vec<String>) {
    let mut bench = with_variables(&VARIABLES, blocks);
    assert_eq!(bench.until(60_000), Next::Finished);
    (lines(&bench), said(&bench))
}

pub(crate) fn lines(bench: &Bench) -> Vec<String> {
    bench.lines().into_iter().map(String::from).collect()
}

/// What each problem says to the kid.
pub(crate) fn said(bench: &Bench) -> Vec<String> {
    let reports = bench.reports.iter();
    reports
        .filter_map(|(_, report)| match report {
            Report::Problem(problem) => Some(problem.error.message()),
            _ => None,
        })
        .collect()
}

/// What these blocks write when nothing goes wrong.
pub(crate) fn written(blocks: &[String]) -> Vec<String> {
    let (lines, said) = run(blocks);
    assert_eq!(said, Vec::<String>::new());
    lines
}

/// What the one problem says when these blocks run.
pub(crate) fn mistake(blocks: &[String]) -> String {
    let (_, said) = run(blocks);
    assert_eq!(said.len(), 1, "{said:?}");
    said.into_iter().next().unwrap()
}

#[test]
fn a_list_block_makes_a_list_of_its_items_in_order() {
    assert_eq!(
        written(&[
            log_value(&numbers(&[3.0, 1.0, 4.0])),
            log_value(&strings(&["R", "B"])),
            log_value(&list_of("Boolean", &[truth(true), truth(false)])),
            log_value(&numbers(&[])),
            log_value(&strings(&[])),
            log_value(&list_of("Boolean", &[])),
            log_value(&list_of(
                "Number",
                &[crate::blocks::two("zonk_math", "plus", 1.0, 2.0)]
            )),
        ]),
        [
            "[3, 1, 4]",
            r#"["R", "B"]"#,
            "[true, false]",
            "[]",
            "[]",
            "[]",
            "[3]"
        ]
    );
}

#[test]
fn items_are_added_read_replaced_and_deleted() {
    assert_eq!(
        written(&[
            set("a", &numbers(&[3.0, 1.0, 4.0])),
            add("a", &num(5.0)),
            log_value(&variable("a")),
            log_value(&item_of(0.0, &variable("a"))),
            log_value(&item_of(3.0, &variable("a"))),
            replace("a", 1.0, &num(9.0)),
            log_value(&variable("a")),
            delete("a", 0.0),
            log_value(&variable("a")),
            delete("a", 2.0),
            log_value(&variable("a")),
            delete_all("a"),
            log_value(&variable("a")),
        ]),
        [
            "[3, 1, 4, 5]",
            "3",
            "5",
            "[3, 9, 4, 5]",
            "[9, 4, 5]",
            "[9, 4]",
            "[]"
        ]
    );
}

#[test]
fn lists_of_strings_and_booleans_work_the_same_way() {
    assert_eq!(
        written(&[
            add("words", &text("t", "R")),
            add("words", &text("t", "G")),
            replace("words", 0.0, &text("t", "B")),
            log_value(&variable("words")),
            log_value(&item_of(1.0, &variable("words"))),
            add("flags", &truth(true)),
            add("flags", &truth(false)),
            delete("flags", 0.0),
            log_value(&variable("flags")),
            log_value(&item_of(0.0, &variable("flags"))),
            log_value(&item_of(1.0, &strings(&["x", "y"]))),
        ]),
        [r#"["B", "G"]"#, "G", "[false]", "false", "y"]
    );
}

#[test]
fn length_and_is_empty_look_at_a_list() {
    assert_eq!(
        written(&[
            log_value(&length_of(&variable("a"))),
            log_value(&is_empty(&variable("a"))),
            set("a", &numbers(&[3.0, 1.0, 4.0])),
            log_value(&length_of(&variable("a"))),
            log_value(&is_empty(&variable("a"))),
            log_value(&length_of(&strings(&["R", "G"]))),
            log_value(&is_empty(&list_of("Boolean", &[]))),
        ]),
        ["0", "true", "3", "false", "2", "true"]
    );
}

#[test]
fn contains_finds_a_value_equal_to_an_item() {
    assert_eq!(
        written(&[
            log_value(&contains(&variable("a"), &num(4.0))),
            set("a", &numbers(&[3.0, 1.0, 4.0])),
            log_value(&contains(&variable("a"), &num(4.0))),
            log_value(&contains(&variable("a"), &num(9.0))),
            log_value(&contains(&strings(&["R", "G"]), &text("t", "G"))),
            log_value(&contains(&strings(&["R", "G"]), &text("t", "g"))),
            log_value(&contains(
                &list_of("Boolean", &[truth(false)]),
                &truth(true)
            )),
        ]),
        ["false", "true", "false", "true", "false", "false"]
    );
}

#[test]
fn a_position_past_the_end_stops_the_stack_and_says_how_long_the_list_is() {
    let five = set("a", &numbers(&[1.0, 2.0, 3.0, 4.0, 5.0]));
    let wanted = "a has 5 items (0–4), so there's no item 7.";
    for block in [
        log_value(&item_of(7.0, &variable("a"))),
        replace("a", 7.0, &num(0.0)),
        delete("a", 7.0),
    ] {
        let (lines, said) = run(&[five.clone(), block, log_value(&variable("a"))]);
        assert_eq!(said, [wanted]);
        assert!(lines.is_empty(), "the stack stopped: {lines:?}");
    }
    assert_eq!(
        mistake(&[five.clone(), log_value(&item_of(5.0, &variable("a")))]),
        "a has 5 items (0–4), so there's no item 5."
    );
    assert_eq!(
        mistake(&[set("a", &numbers(&[1.0])), delete("a", 1.0)]),
        "a has 1 item (0), so there's no item 1."
    );
    assert_eq!(
        mistake(&[log_value(&item_of(3.0, &numbers(&[1.0, 2.0])))]),
        "The list has 2 items (0–1), so there's no item 3."
    );
}

#[test]
fn a_position_in_an_empty_list_says_the_list_is_empty() {
    let wanted = "a is empty, so there's no item 0. Add something to it first.";
    for block in [
        log_value(&item_of(0.0, &variable("a"))),
        replace("a", 0.0, &num(1.0)),
        delete("a", 0.0),
    ] {
        assert_eq!(mistake(&[block]), wanted);
    }
}

#[test]
fn a_position_that_isnt_a_whole_number_from_0_is_a_mistake() {
    let three = set("a", &numbers(&[1.0, 2.0, 3.0]));
    for (position, written) in [(-1.0, "-1"), (1.5, "1.5"), (-0.5, "-0.5")] {
        let wanted =
            format!("There's no item {written}. Positions are whole numbers: 0, 1, 2 and so on.");
        for block in [
            log_value(&item_of(position, &variable("a"))),
            replace("a", position, &num(0.0)),
            delete("a", position),
        ] {
            assert_eq!(mistake(&[three.clone(), block]), wanted);
        }
    }
}

#[test]
fn a_list_stops_at_a_thousand_items() {
    let mut bench = with_variables(
        &VARIABLES,
        &[around(
            "zonk_forever",
            &[add("a", &num(1.0)), crate::blocks::change_n()],
        )],
    );
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(
        said(&bench),
        [
            "a can hold 1,000 items at most, so I stopped this stack. Check for a loop that keeps adding to it."
        ]
    );
    let inside = bench.run.inside();
    let count = |name: &str| {
        let found = inside.variables.iter().find(|(found, _)| found == name);
        found.map(|(_, value)| value.clone()).unwrap()
    };
    assert_eq!(
        count("a").as_list().map(zonk_engine::List::len),
        Some(MOST_ITEMS)
    );
    assert_eq!(count("n").as_number(), 1_000.0);
}

/// A "numbers from" block. A number that isn't typed in comes from the variable `n`.
pub(crate) fn numbers_from(from: &str, to: &str, by: Option<&str>) -> String {
    let mut slots = vec![("FROM", from), ("TO", to)];
    slots.extend(by.map(|by| ("BY", by)));
    with("zonk_numbers", "count", "", &slots)
}

pub(crate) fn count(from: f64, to: f64, by: Option<f64>) -> String {
    let by = by.map(num);
    numbers_from(&num(from), &num(to), by.as_deref())
}

#[test]
fn numbers_from_counts_to_its_end_and_includes_it() {
    assert_eq!(
        written(&[
            log_value(&count(0.0, 4.0, None)),
            log_value(&count(3.0, 1.0, None)),
            log_value(&count(7.0, 7.0, None)),
            log_value(&count(0.0, 10.0, Some(5.0))),
            log_value(&count(0.0, 9.0, Some(4.0))),
            log_value(&count(10.0, 0.0, Some(-5.0))),
            log_value(&count(0.0, 1.0, Some(0.25))),
            log_value(&length_of(&count(0.0, 19.0, None))),
            log_value(&item_of(2.0, &count(10.0, 1.0, None))),
        ]),
        [
            "[0, 1, 2, 3, 4]",
            "[3, 2, 1]",
            "[7]",
            "[0, 5, 10]",
            "[0, 4, 8]",
            "[10, 5, 0]",
            "[0, 0.25, 0.5, 0.75, 1]",
            "20",
            "8"
        ]
    );
}

#[test]
fn numbers_from_is_a_list_like_any_other() {
    assert_eq!(
        written(&[
            set("a", &count(1.0, 3.0, None)),
            add("a", &num(9.0)),
            log_value(&variable("a")),
            log_value(&contains(&count(1.0, 3.0, None), &num(2.0))),
        ]),
        ["[1, 2, 3, 9]", "true"]
    );
}

#[test]
fn a_step_worked_out_while_running_that_points_the_wrong_way_gives_no_numbers() {
    // `n` starts at 0, then is -1.
    let down = set("n", &num(-1.0));
    assert_eq!(
        written(&[
            down,
            log_value(&numbers_from(&num(0.0), &num(10.0), Some(&variable("n")))),
            log_value(&numbers_from(&num(10.0), &num(0.0), Some(&variable("n")))),
        ]),
        ["[]", "[10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0]"]
    );
}

#[test]
fn counting_by_zero_while_running_stops_the_stack() {
    let by_n = numbers_from(&num(0.0), &num(10.0), Some(&variable("n")));
    assert_eq!(
        mistake(&[log_value(&by_n)]),
        "Counting by 0 never gets anywhere. Use a number that isn't 0."
    );
}

#[test]
fn numbers_from_as_a_list_stops_at_a_thousand_numbers() {
    assert_eq!(
        written(&[log_value(&length_of(&count(1.0, 1000.0, None)))]),
        ["1000"]
    );
    assert_eq!(
        mistake(&[log_value(&length_of(&count(0.0, 1000.0, None)))]),
        "The list can hold 1,000 items at most, so I stopped this stack. Check for a loop that keeps adding to it."
    );
}

#[test]
fn a_copy_of_a_list_changes_alone() {
    assert_eq!(
        written(&[
            set("a", &numbers(&[1.0, 2.0])),
            set("b", &variable("a")),
            add("b", &num(3.0)),
            replace("b", 0.0, &num(9.0)),
            log_value(&variable("a")),
            log_value(&variable("b")),
            delete_all("a"),
            log_value(&variable("b")),
        ]),
        ["[1, 2]", "[9, 2, 3]", "[9, 2, 3]"]
    );
}

/// A project where `f` takes the list `from` and gives a list back, with these blocks under its
/// function block, and these under "when started".
pub(crate) fn with_function(started: &[String], body: &[String]) -> Bench {
    let define = with_next(
        &block("zonk_function", "def", r#""FUNCTION":"f""#, ""),
        body,
    );
    let text = project(&[when_started(started), define]).replacen(
        '{',
        r#"{"zonk_functions":[{"id":"f","name":"copy","inputs":[
            {"id":"in","name":"from","type":"ListOfNumber"}],"gives":"ListOfNumber"}],
           "variables":[{"id":"a","name":"a","type":"ListOfNumber"},
            {"id":"b","name":"b","type":"ListOfNumber"},
            {"id":"i","name":"i","type":"Number"}],"#,
        1,
    );
    Bench::from_text(&text)
}

pub(crate) fn call(list: &str) -> String {
    with(
        "zonk_call_value",
        "call",
        r#""FUNCTION":"f""#,
        &[("IN_in", list)],
    )
}

pub(crate) fn input() -> String {
    block("zonk_input", "input", r#""INPUT":"in""#, "")
}

pub(crate) fn give_back(value: &str) -> String {
    block("zonk_return_value", "ret", "", &slot("VALUE", value))
}

#[test]
fn a_function_gets_its_own_copy_of_a_list() {
    // The function changes the caller's variable while it holds a copy, then changes its copy.
    let set_input = block(
        "zonk_set_input",
        "set_in",
        r#""INPUT":"in""#,
        &slot("VALUE", &numbers(&[7.0])),
    );
    let mut bench = with_function(
        &[
            set("a", &numbers(&[1.0, 2.0])),
            set("b", &call(&variable("a"))),
            log_value(&variable("a")),
            log_value(&variable("b")),
        ],
        &[
            add("a", &num(3.0)),
            log_value(&input()),
            log_value(&item_of(1.0, &input())),
            set_input,
            give_back(&input()),
        ],
    );
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(said(&bench), Vec::<String>::new());
    assert_eq!(lines(&bench), ["[1, 2]", "2", "[1, 2, 3]", "[7]"]);
}

#[test]
fn a_mistake_with_an_input_names_the_input() {
    let mut bench = with_function(
        &[set("b", &call(&variable("a")))],
        &[log_value(&item_of(0.0, &input())), give_back(&input())],
    );
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(
        said(&bench),
        ["from is empty, so there's no item 0. Add something to it first."]
    );
}

const TWO_LISTS: [(&str, &str); 2] = [("a", "ListOfNumber"), ("b", "ListOfNumber")];

fn equal(op: &str, left: &str, right: &str) -> String {
    with(
        "zonk_compare",
        "c",
        &format!(r#""OP":"{op}""#),
        &[("A", left), ("B", right)],
    )
}

#[test]
fn a_list_variable_starts_empty_and_is_written_in_brackets() {
    let print = block("zonk_print", "p", "", &slot("TEXT", &variable("a")));
    let mut bench = with_variables(
        &[
            ("a", "ListOfNumber"),
            ("s", "ListOfString"),
            ("t", "ListOfBoolean"),
        ],
        &[print, log_value(&variable("s")), log_value(&variable("t"))],
    );
    bench.until(0);
    assert_eq!(bench.problems(), Vec::<String>::new());
    assert_eq!(bench.printed(), ["[]"]);
    assert_eq!(bench.lines(), ["[]", "[]"]);
}

#[test]
fn a_list_set_from_another_is_equal_to_it() {
    let mut bench = with_variables(
        &TWO_LISTS,
        &[
            set("b", &variable("a")),
            log_value(&equal("equal", &variable("a"), &variable("b"))),
            log_value(&equal("not_equal", &variable("a"), &variable("b"))),
            log_value(&variable("b")),
        ],
    );
    bench.until(0);
    assert_eq!(bench.problems(), Vec::<String>::new());
    assert_eq!(bench.lines(), ["true", "false", "[]"]);
}

#[test]
fn a_list_goes_into_a_function_and_comes_back() {
    let call = with(
        "zonk_call_value",
        "call",
        r#""FUNCTION":"f""#,
        &[("IN_in", &variable("a"))],
    );
    let input = block("zonk_input", "input", r#""INPUT":"in""#, "");
    let define = with_next(
        &block("zonk_function", "def", r#""FUNCTION":"f""#, ""),
        &[block(
            "zonk_return_value",
            "ret",
            "",
            &slot("VALUE", &input),
        )],
    );
    let stacks = [
        when_started(&[set("b", &call), log_value(&variable("b"))]),
        define,
    ];
    let text = project(&stacks).replacen(
        '{',
        r#"{"zonk_functions":[{"id":"f","name":"copy","inputs":[
            {"id":"in","name":"from","type":"ListOfNumber"}],"gives":"ListOfNumber"}],
           "variables":[{"id":"a","name":"a","type":"ListOfNumber"},
            {"id":"b","name":"b","type":"ListOfNumber"}],"#,
        1,
    );
    let mut bench = Bench::from_text(&text);
    bench.until(0);
    assert_eq!(bench.problems(), Vec::<String>::new());
    assert_eq!(bench.lines(), ["[]"]);
}

/// Steps once, then gives the item the stack's last block touched: the list's name and the
/// item's position.
fn touched_after_step(bench: &mut Bench) -> Option<(String, usize)> {
    bench.run.step();
    assert_eq!(bench.until(1_000), Next::Paused);
    let inside = bench.run.inside();
    let stack = inside.stacks.first().unwrap();
    let touched = stack.touched?;
    let name = match touched.list {
        Listed::Variable(place) => inside.variables.get(place)?.0.clone(),
        Listed::Input(place) => {
            let call = stack.calls.first().unwrap();
            call.inputs.get(place)?.0.clone()
        }
    };
    Some((name, touched.position))
}

fn stepped(blocks: &[String]) -> Bench {
    let mut bench = with_variables(&VARIABLES, blocks);
    bench.run.step();
    assert_eq!(bench.until(0), Next::Paused);
    bench
}

#[test]
fn the_debugger_sees_the_item_a_block_read_or_changed() {
    let mut bench = stepped(&[
        set("a", &numbers(&[3.0, 1.0, 4.0])),
        log_value(&item_of(1.0, &variable("a"))),
        replace("a", 2.0, &num(9.0)),
        add("a", &num(5.0)),
        delete("a", 0.0),
        set("n", &length_of(&variable("a"))),
        log_value(&item_of(0.0, &numbers(&[7.0]))),
        set("b", &variable("a")),
        add("b", &num(1.0)),
        delete_all("b"),
        log_value(&variable("n")),
    ]);
    assert_eq!(bench.run.inside().stacks[0].touched, None);
    let item = |name: &str, position| Some((name.to_owned(), position));
    let after: Vec<_> = (0..10).map(|_| touched_after_step(&mut bench)).collect();
    assert_eq!(
        after,
        [
            // Setting a whole list touches no one item.
            None,
            item("a", 1),
            item("a", 2),
            item("a", 3),
            // A deleted item is gone, and reading the length or a list with no name marks none.
            None,
            None,
            None,
            None,
            item("b", 3),
            None,
        ]
    );
}

#[test]
fn an_item_stays_marked_until_the_stack_s_next_block_and_is_gone_when_it_ends() {
    let mut bench = stepped(&[add("a", &num(1.0)), log_value(&variable("a"))]);
    assert_eq!(touched_after_step(&mut bench), Some(("a".to_owned(), 0)));
    // Looking again changes nothing.
    assert_eq!(
        bench.run.inside().stacks[0]
            .touched
            .map(|touched| touched.position),
        Some(0)
    );
    bench.run.step();
    assert_eq!(bench.until(1_000), Next::Finished);
    assert_eq!(bench.run.inside().stacks[0].touched, None);
}

#[test]
fn an_input_s_item_is_marked_only_inside_its_function() {
    let mut bench = with_function(
        &[
            set("a", &numbers(&[4.0, 5.0])),
            set("b", &call(&variable("a"))),
            log_value(&variable("b")),
        ],
        &[log_value(&item_of(1.0, &input())), give_back(&input())],
    );
    bench.run.step();
    assert_eq!(bench.until(0), Next::Paused);
    // Past the set, into the function, then past the block that reads the input's item.
    assert_eq!(touched_after_step(&mut bench), None);
    assert_eq!(touched_after_step(&mut bench), None);
    assert_eq!(touched_after_step(&mut bench), Some(("from".to_owned(), 1)));
    // Back out of the function, its inputs are gone, so nothing is marked.
    assert_eq!(touched_after_step(&mut bench), None);
    assert!(bench.run.inside().stacks[0].calls.is_empty());
}

pub(crate) fn join(first: &str, second: &str) -> String {
    with("zonk_list_join", "join", "", &[("A", first), ("B", second)])
}

pub(crate) fn remove(list: &str, item: &str) -> String {
    change_list("zonk_list_remove", list, &[("ITEM", item)])
}

pub(crate) fn insert(list: &str, item: &str, position: f64) -> String {
    let position = num(position);
    change_list(
        "zonk_list_insert",
        list,
        &[("ITEM", item), ("INDEX", &position)],
    )
}

pub(crate) fn position_of(item: &str, list: &str) -> String {
    with(
        "zonk_list_position",
        "where",
        "",
        &[("ITEM", item), ("LIST", list)],
    )
}

pub(crate) fn last_of(list: &str) -> String {
    with("zonk_list_last", "last", "", &[("LIST", list)])
}

pub(crate) fn random_of(list: &str) -> String {
    with("zonk_list_random", "random", "", &[("LIST", list)])
}

#[test]
fn joining_two_lists_gives_a_new_one_and_leaves_both_alone() {
    assert_eq!(
        written(&[
            set("a", &numbers(&[1.0, 2.0])),
            set("b", &numbers(&[3.0])),
            log_value(&join(&variable("a"), &variable("b"))),
            log_value(&join(&variable("b"), &variable("a"))),
            log_value(&join(&variable("a"), &variable("a"))),
            log_value(&variable("a")),
            log_value(&variable("b")),
        ]),
        ["[1, 2, 3]", "[3, 1, 2]", "[1, 2, 1, 2]", "[1, 2]", "[3]"]
    );
    assert_eq!(
        written(&[
            log_value(&join(&variable("a"), &variable("b"))),
            log_value(&join(&variable("a"), &numbers(&[7.0]))),
            log_value(&join(&strings(&["R"]), &variable("words"))),
            log_value(&join(&strings(&["R"]), &strings(&["G", "B"]))),
            log_value(&join(
                &variable("flags"),
                &list_of("Boolean", &[truth(true)])
            )),
        ]),
        ["[]", "[7]", r#"["R"]"#, r#"["R", "G", "B"]"#, "[true]"]
    );
}

/// Blocks that leave 600 items in the list `a`.
fn six_hundred() -> Vec<String> {
    vec![
        set("a", &count(1.0, 600.0, None)),
        log_value(&length_of(&variable("a"))),
    ]
}

#[test]
fn joining_past_a_thousand_items_stops_the_stack() {
    let mut blocks = six_hundred();
    blocks.push(set("b", &join(&variable("a"), &variable("a"))));
    blocks.push(log_value(&text("t", "not reached")));
    let (lines, said) = run(&blocks);
    assert_eq!(lines, ["600"]);
    assert_eq!(
        said,
        [
            "The list can hold 1,000 items at most, so I stopped this stack. Check for a loop that keeps adding to it."
        ]
    );
    // Exactly a thousand fits.
    assert_eq!(
        written(&[
            set("a", &count(1.0, 500.0, None)),
            log_value(&length_of(&join(&variable("a"), &variable("a")))),
        ]),
        ["1000"]
    );
}

#[test]
fn remove_takes_out_every_match_and_no_match_is_fine() {
    assert_eq!(
        written(&[
            set("a", &numbers(&[3.0, 1.0, 3.0, 4.0, 3.0])),
            remove("a", &num(3.0)),
            log_value(&variable("a")),
            remove("a", &num(9.0)),
            log_value(&variable("a")),
            remove("a", &num(1.0)),
            remove("a", &num(4.0)),
            log_value(&variable("a")),
            remove("a", &num(4.0)),
            log_value(&variable("a")),
        ]),
        ["[1, 4]", "[1, 4]", "[]", "[]"]
    );
    assert_eq!(
        written(&[
            set("words", &strings(&["R", "G", "r", "R"])),
            remove("words", &text("t", "R")),
            log_value(&variable("words")),
            set(
                "flags",
                &list_of("Boolean", &[truth(true), truth(false), truth(true)])
            ),
            remove("flags", &truth(true)),
            log_value(&variable("flags")),
        ]),
        [r#"["G", "r"]"#, "[false]"]
    );
}

#[test]
fn insert_puts_an_item_in_and_moves_the_rest_up() {
    assert_eq!(
        written(&[
            insert("a", &num(5.0), 0.0),
            log_value(&variable("a")),
            insert("a", &num(1.0), 0.0),
            log_value(&variable("a")),
            insert("a", &num(9.0), 2.0),
            log_value(&variable("a")),
            insert("a", &num(3.0), 1.0),
            log_value(&variable("a")),
            insert("words", &text("t", "G"), 0.0),
            insert("words", &text("t", "R"), 0.0),
            log_value(&variable("words")),
            insert("flags", &truth(false), 0.0),
            log_value(&variable("flags")),
        ]),
        [
            "[5]",
            "[1, 5]",
            "[1, 5, 9]",
            "[1, 3, 5, 9]",
            r#"["R", "G"]"#,
            "[false]"
        ]
    );
}

#[test]
fn inserting_past_the_end_or_at_a_position_that_isnt_whole_is_a_mistake() {
    let three = set("a", &numbers(&[1.0, 2.0, 3.0]));
    let (lines, said) = run(&[
        three.clone(),
        insert("a", &num(0.0), 4.0),
        log_value(&variable("a")),
    ]);
    assert_eq!(
        said,
        ["a has 3 items, so a new one can go at 0 to 3, not at 4."]
    );
    assert!(lines.is_empty(), "the stack stopped: {lines:?}");
    assert_eq!(
        mistake(&[insert("a", &num(0.0), 1.0)]),
        "a is empty, so a new item can only go at 0, not at 1."
    );
    assert_eq!(
        mistake(&[set("a", &numbers(&[1.0])), insert("a", &num(0.0), 7.0)]),
        "a has 1 item, so a new one can go at 0 or 1, not at 7."
    );
    for (position, written) in [(-1.0, "-1"), (1.5, "1.5")] {
        assert_eq!(
            mistake(&[three.clone(), insert("a", &num(0.0), position)]),
            format!("There's no item {written}. Positions are whole numbers: 0, 1, 2 and so on.")
        );
    }
}

#[test]
fn inserting_into_a_full_list_stops_the_stack() {
    let (lines, said) = run(&[
        set("a", &count(1.0, 1000.0, None)),
        insert("a", &num(0.0), 0.0),
        log_value(&text("t", "not reached")),
    ]);
    assert!(lines.is_empty(), "the stack stopped: {lines:?}");
    assert_eq!(
        said,
        [
            "a can hold 1,000 items at most, so I stopped this stack. Check for a loop that keeps adding to it."
        ]
    );
    assert_eq!(
        written(&[
            set("a", &count(1.0, 999.0, None)),
            insert("a", &num(0.0), 999.0),
            log_value(&length_of(&variable("a"))),
            log_value(&last_of(&variable("a"))),
        ]),
        ["1000", "0"]
    );
}

#[test]
fn position_of_is_where_a_value_comes_first() {
    assert_eq!(
        written(&[
            set("a", &numbers(&[3.0, 1.0, 3.0])),
            log_value(&position_of(&num(3.0), &variable("a"))),
            log_value(&position_of(&num(1.0), &variable("a"))),
            log_value(&position_of(&text("t", "B"), &strings(&["R", "G", "B"]))),
            log_value(&position_of(
                &truth(false),
                &list_of("Boolean", &[truth(true), truth(false)])
            )),
        ]),
        ["0", "1", "2", "1"]
    );
}

#[test]
fn position_of_a_value_that_isnt_there_stops_the_stack() {
    let (lines, said) = run(&[
        set("a", &numbers(&[3.0, 1.0])),
        log_value(&position_of(&num(9.0), &variable("a"))),
        log_value(&text("t", "not reached")),
    ]);
    assert_eq!(said, ["a doesn't contain 9. Check with contains first."]);
    assert!(lines.is_empty(), "the stack stopped: {lines:?}");
    assert_eq!(
        mistake(&[log_value(&position_of(&num(0.0), &variable("a")))]),
        "a doesn't contain 0. Check with contains first."
    );
    assert_eq!(
        mistake(&[log_value(&position_of(
            &text("t", "kiwi"),
            &strings(&["Kiwi"])
        ))]),
        "The list doesn't contain \"kiwi\". Check with contains first."
    );
}

#[test]
fn last_item_of_gives_the_item_at_the_end() {
    assert_eq!(
        written(&[
            set("a", &numbers(&[3.0, 1.0, 4.0])),
            log_value(&last_of(&variable("a"))),
            add("a", &num(7.0)),
            log_value(&last_of(&variable("a"))),
            log_value(&last_of(&numbers(&[5.0]))),
            log_value(&last_of(&strings(&["R", "G"]))),
            log_value(&last_of(&list_of("Boolean", &[truth(true), truth(false)]))),
        ]),
        ["4", "7", "5", "G", "false"]
    );
}

#[test]
fn the_last_or_a_random_item_of_an_empty_list_stops_the_stack() {
    for (block, wanted) in [
        (last_of(&variable("a")), "last item"),
        (random_of(&variable("a")), "random item"),
    ] {
        let (lines, said) = run(&[log_value(&block), log_value(&text("t", "not reached"))]);
        assert_eq!(
            said,
            [format!(
                "a is empty, so there's no {wanted}. Check with \"is empty?\" first."
            )]
        );
        assert!(lines.is_empty(), "the stack stopped: {lines:?}");
    }
    assert_eq!(
        mistake(&[log_value(&last_of(&list_of("String", &[])))]),
        "The list is empty, so there's no last item. Check with \"is empty?\" first."
    );
    assert_eq!(
        mistake(&[log_value(&random_of(&list_of("Number", &[])))]),
        "The list is empty, so there's no random item. Check with \"is empty?\" first."
    );
}

#[test]
fn random_item_of_picks_from_the_list_with_the_engine_s_random_numbers() {
    // The loop fills `b` with picks until it is full, which stops the stack.
    let picks = || {
        let mut bench = with_variables(
            &VARIABLES,
            &[
                set("a", &numbers(&[10.0, 20.0, 30.0])),
                around("zonk_forever", &[add("b", &random_of(&variable("a")))]),
            ],
        );
        assert_eq!(bench.until(60_000), Next::Finished);
        let inside = bench.run.inside();
        let found = inside.variables.iter().find(|(name, _)| name == "b");
        found.map(|(_, value)| value.to_string()).unwrap()
    };
    let first = picks();
    let count = |item: &str| first.matches(item).count();
    assert_eq!(count("10") + count("20") + count("30"), MOST_ITEMS);
    for item in ["10", "20", "30"] {
        assert!(count(item) > 250, "{item} was picked {} times", count(item));
    }
    // The test bench's random numbers start the same way each time.
    assert_eq!(picks(), first);
    assert_eq!(
        written(&[log_value(&random_of(&strings(&["only"])))]),
        ["only"]
    );
}

#[test]
fn the_debugger_sees_the_item_that_was_inserted_found_or_picked() {
    let mut bench = stepped(&[
        set("a", &numbers(&[1.0, 2.0, 3.0])),
        insert("a", &num(9.0), 1.0),
        log_value(&position_of(&num(3.0), &variable("a"))),
        log_value(&last_of(&variable("a"))),
        remove("a", &num(9.0)),
        log_value(&variable("n")),
    ]);
    assert_eq!(touched_after_step(&mut bench), None);
    assert_eq!(touched_after_step(&mut bench), Some(("a".into(), 1)));
    assert_eq!(touched_after_step(&mut bench), Some(("a".into(), 3)));
    assert_eq!(touched_after_step(&mut bench), Some(("a".into(), 3)));
    assert_eq!(touched_after_step(&mut bench), None);
}

pub(crate) fn split(value: &str, by: &str) -> String {
    with(
        "zonk_split",
        "split",
        "",
        &[("TEXT", value), ("BY", &text("by", by))],
    )
}

pub(crate) fn join_with(list: &str, between: &str) -> String {
    with(
        "zonk_list_to_string",
        "joined",
        "",
        &[("LIST", list), ("WITH", &text("with", between))],
    )
}

pub(crate) fn letters_of(value: &str) -> String {
    with("zonk_letters", "letters", "", &[("TEXT", value)])
}

pub(crate) fn letter_of(position: f64, value: &str) -> String {
    with(
        "zonk_letter",
        "letter",
        "",
        &[("INDEX", &num(position)), ("TEXT", value)],
    )
}

#[test]
fn split_cuts_a_string_at_each_separator() {
    assert_eq!(
        written(&[
            log_value(&split(&text("t", "red,green,blue"), ",")),
            log_value(&split(&text("t", "no commas here"), ",")),
            log_value(&split(&text("t", ",a,"), ",")),
            log_value(&split(&text("t", ""), ",")),
            log_value(&split(&text("t", "one, two"), ", ")),
            log_value(&split(&text("t", "añb"), "ñ")),
            log_value(&split(&text("t", "añ"), "")),
            log_value(&length_of(&split(&text("t", ""), ""))),
        ]),
        [
            r#"["red", "green", "blue"]"#,
            r#"["no commas here"]"#,
            r#"["", "a", ""]"#,
            r#"[""]"#,
            r#"["one", "two"]"#,
            r#"["a", "b"]"#,
            r#"["a", "ñ"]"#,
            "0",
        ]
    );
}

#[test]
fn join_with_writes_a_list_as_one_string() {
    assert_eq!(
        written(&[
            set("words", &strings(&["red", "green", "blue"])),
            log_value(&join_with(&variable("words"), ", ")),
            log_value(&join_with(&variable("words"), "")),
            log_value(&join_with(&numbers(&[1.0, 2.5]), " and ")),
            log_value(&join_with(
                &list_of("Boolean", &[truth(true), truth(false)]),
                "/"
            )),
            log_value(&join_with(&strings(&["only"]), ", ")),
            log_value(&equal(
                "equal",
                &join_with(&variable("a"), ", "),
                &text("e", "")
            )),
            // The list stays as it was.
            log_value(&variable("words")),
        ]),
        [
            "red, green, blue",
            "redgreenblue",
            "1 and 2.5",
            "true/false",
            "only",
            "true",
            r#"["red", "green", "blue"]"#,
        ]
    );
}

#[test]
fn joining_what_split_gave_makes_the_string_again() {
    for value in ["red,green,blue", ",a,", "", "plain", "a,,b"] {
        assert_eq!(
            written(&[log_value(&equal(
                "equal",
                &join_with(&split(&text("t", value), ","), ","),
                &text("same", value)
            ))]),
            ["true"],
            "{value:?}"
        );
    }
}

#[test]
fn letters_of_gives_each_letter_and_letter_of_gives_one() {
    assert_eq!(
        written(&[
            log_value(&letters_of(&text("t", "añ🙂"))),
            log_value(&length_of(&letters_of(&text("t", "")))),
            log_value(&letter_of(0.0, &text("t", "añ🙂"))),
            log_value(&letter_of(1.0, &text("t", "añ🙂"))),
            log_value(&letter_of(2.0, &text("t", "añ🙂"))),
        ]),
        [r#"["a", "ñ", "🙂"]"#, "0", "a", "ñ", "🙂"]
    );
}

#[test]
fn a_letter_the_string_doesnt_have_stops_the_stack() {
    let (lines, said) = run(&[
        log_value(&letter_of(5.0, &text("t", "hello"))),
        log_value(&text("t", "not reached")),
    ]);
    assert_eq!(
        said,
        ["The string has 5 letters (0–4), so there's no letter 5."]
    );
    assert!(lines.is_empty(), "the stack stopped: {lines:?}");
    assert_eq!(
        mistake(&[log_value(&letter_of(0.0, &text("t", "")))]),
        "The string is empty, so there's no letter 0. Check its length first."
    );
    assert_eq!(
        mistake(&[log_value(&letter_of(3.0, &text("t", "a")))]),
        "The string has 1 letter (0), so there's no letter 3."
    );
    for (position, written) in [(-1.0, "-1"), (1.5, "1.5")] {
        assert_eq!(
            mistake(&[log_value(&letter_of(position, &text("t", "hello")))]),
            format!("There's no letter {written}. Positions are whole numbers: 0, 1, 2 and so on.")
        );
    }
}

/// A block that gives `piece` this many times in a row.
fn long_string(piece: &str, times: f64) -> String {
    with(
        "zonk_string_times",
        "long",
        "",
        &[("TEXT", &text("piece", piece)), ("TIMES", &num(times))],
    )
}

#[test]
fn split_and_letters_of_stop_at_a_thousand_items() {
    let full = "The list can hold 1,000 items at most, so I stopped this stack. Check for a loop that keeps adding to it.";
    assert_eq!(
        written(&[
            log_value(&length_of(&letters_of(&long_string("a", 1000.0)))),
            log_value(&length_of(&split(&long_string("a,", 999.0), ","))),
        ]),
        ["1000", "1000"]
    );
    for block in [
        letters_of(&long_string("a", 1001.0)),
        split(&long_string("a,", 1000.0), ","),
        split(&long_string("a", 1001.0), ""),
    ] {
        let (lines, said) = run(&[
            log_value(&length_of(&block)),
            log_value(&text("t", "not reached")),
        ]);
        assert_eq!(said, [full]);
        assert!(lines.is_empty(), "the stack stopped: {lines:?}");
    }
}

#[test]
fn join_with_stops_at_the_longest_string() {
    let halves = list_of(
        "String",
        &[long_string("a", 5000.0), long_string("a", 5000.0)],
    );
    assert_eq!(
        written(&[log_value(&equal(
            "equal",
            &join_with(&halves, ""),
            &long_string("a", 10000.0)
        ))]),
        ["true"]
    );
    let (lines, said) = run(&[
        log_value(&join_with(&halves, "-")),
        log_value(&text("t", "not reached")),
    ]);
    assert_eq!(
        said,
        [
            "That string would be longer than 10000 letters, which is too long for me. Make it shorter."
        ]
    );
    assert!(lines.is_empty(), "the stack stopped: {lines:?}");
}

/// One of "sum of", "average of", "smallest of" and "largest of".
pub(crate) fn tool(kind: &str, list: &str) -> String {
    with(&format!("zonk_list_{kind}"), kind, "", &[("LIST", list)])
}

pub(crate) fn sort(list: &str, order: &str) -> String {
    let fields = format!(r#""ORDER":"{order}""#);
    with("zonk_list_sort", "sort", &fields, &[("LIST", list)])
}

pub(crate) fn reverse(list: &str) -> String {
    with("zonk_list_reverse", "reverse", "", &[("LIST", list)])
}

/// What each number-list tool gives for these numbers: sum, average, smallest, largest.
fn tools(items: &[f64]) -> Vec<String> {
    let mut blocks = vec![set("a", &numbers(items))];
    for kind in ["sum", "average", "smallest", "largest"] {
        blocks.push(log_value(&tool(kind, &variable("a"))));
    }
    written(&blocks)
}

#[test]
fn the_number_list_tools_work_one_number_out_from_a_list() {
    assert_eq!(tools(&[3.0, 1.0, 4.0, 2.0]), ["10", "2.5", "1", "4"]);
    assert_eq!(tools(&[7.0]), ["7", "7", "7", "7"]);
    assert_eq!(
        tools(&[-2.0, 0.5, -7.25]),
        ["-8.75", "-2.9166666666666665", "-7.25", "0.5"]
    );
    assert_eq!(tools(&[2.0, 2.0]), ["4", "2", "2", "2"]);
    // A list with no name works the same way.
    assert_eq!(
        written(&[
            log_value(&tool("sum", &numbers(&[1.5, 2.5]))),
            log_value(&tool("largest", &count(1.0, 100.0, None))),
            log_value(&tool("sum", &count(1.0, 100.0, None))),
        ]),
        ["4", "100", "5050"]
    );
}

#[test]
fn the_sum_of_an_empty_list_is_0_and_the_others_stop_the_stack() {
    assert_eq!(
        written(&[
            log_value(&tool("sum", &variable("a"))),
            log_value(&tool("sum", &list_of("Number", &[]))),
        ]),
        ["0", "0"]
    );
    for (kind, wanted) in [
        ("average", "average"),
        ("smallest", "smallest item"),
        ("largest", "largest item"),
    ] {
        let (lines, said) = run(&[
            log_value(&tool(kind, &variable("a"))),
            log_value(&text("t", "not reached")),
        ]);
        assert_eq!(
            said,
            [format!(
                "a is empty, so there's no {wanted}. Check with \"is empty?\" first."
            )]
        );
        assert!(lines.is_empty(), "the stack stopped: {lines:?}");
        assert_eq!(
            mistake(&[log_value(&tool(kind, &list_of("Number", &[])))]),
            format!("The list is empty, so there's no {wanted}. Check with \"is empty?\" first.")
        );
    }
}

#[test]
fn sort_and_reverse_give_a_new_list_and_leave_theirs_alone() {
    assert_eq!(
        written(&[
            set("a", &numbers(&[3.0, -1.5, 10.0, 3.0])),
            log_value(&sort(&variable("a"), "up")),
            log_value(&sort(&variable("a"), "down")),
            log_value(&reverse(&variable("a"))),
            log_value(&variable("a")),
            set("b", &sort(&variable("a"), "up")),
            add("b", &num(99.0)),
            log_value(&variable("a")),
            log_value(&variable("b")),
        ]),
        [
            "[-1.5, 3, 3, 10]",
            "[10, 3, 3, -1.5]",
            "[3, 10, -1.5, 3]",
            "[3, -1.5, 10, 3]",
            "[3, -1.5, 10, 3]",
            "[-1.5, 3, 3, 10, 99]",
        ]
    );
    assert_eq!(
        written(&[
            set("words", &strings(&["pear", "Fig", "apple"])),
            log_value(&sort(&variable("words"), "up")),
            log_value(&sort(&variable("words"), "down")),
            log_value(&reverse(&variable("words"))),
            log_value(&variable("words")),
            log_value(&reverse(&list_of("Boolean", &[truth(true), truth(false)]))),
            log_value(&sort(&variable("a"), "up")),
            log_value(&reverse(&variable("a"))),
            log_value(&sort(&numbers(&[5.0]), "down")),
        ]),
        [
            r#"["Fig", "apple", "pear"]"#,
            r#"["pear", "apple", "Fig"]"#,
            r#"["apple", "Fig", "pear"]"#,
            r#"["pear", "Fig", "apple"]"#,
            "[false, true]",
            "[]",
            "[]",
            "[5]",
        ]
    );
}

#[test]
fn the_debugger_sees_where_the_smallest_and_largest_numbers_are() {
    let mut bench = stepped(&[
        set("a", &numbers(&[3.0, 1.0, 4.0, 1.0, 4.0])),
        log_value(&tool("smallest", &variable("a"))),
        log_value(&tool("largest", &variable("a"))),
        log_value(&tool("sum", &variable("a"))),
        log_value(&variable("n")),
    ]);
    assert_eq!(touched_after_step(&mut bench), None);
    assert_eq!(touched_after_step(&mut bench), Some(("a".into(), 1)));
    assert_eq!(touched_after_step(&mut bench), Some(("a".into(), 2)));
    assert_eq!(touched_after_step(&mut bench), None);
}
