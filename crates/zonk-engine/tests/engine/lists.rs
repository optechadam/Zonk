//! Lists: a variable that holds several values of one type.

use zonk_engine::{
    fixtures::{log_value, variable},
    testing::Bench,
    testing::{block, project, slot, when_started, with_next},
};

use crate::blocks::{set, with, with_variables};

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
