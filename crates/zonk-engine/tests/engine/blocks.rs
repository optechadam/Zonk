//! Blocks for the running tests, beyond the ones in `zonk_engine::fixtures`.

use std::{collections::BTreeSet, time::Duration};

use zonk_board::HardwareError;
use zonk_engine::{
    Next,
    fixtures::log_value,
    testing::{Bench, block, number, project, slot, when_started, with_next},
};
use zonk_errors::ZonkError;

pub(crate) fn when_received(message: &str, blocks: &[String]) -> String {
    let fields = format!(r#""MESSAGE":{{"id":"{message}"}}"#);
    with_next(
        &block("zonk_when_received", "received", &fields, ""),
        blocks,
    )
}

pub(crate) fn when_pressed(blocks: &[String]) -> String {
    let fields = r#""SOCKET":"D16""#;
    with_next(
        &block("mod:led_button:when_pressed", "pressed", fields, ""),
        blocks,
    )
}

pub(crate) fn when_closer(limit: f64, blocks: &[String]) -> String {
    let fields = format!(r#""SOCKET":"D22","LIMIT":{limit},"UNIT":"cm""#);
    with_next(
        &block("mod:distance:when_closer", "closer", &fields, ""),
        blocks,
    )
}

pub(crate) fn when_light(above: bool, limit: f64, blocks: &[String]) -> String {
    let compare = if above { "above" } else { "below" };
    let fields = format!(r#""SOCKET":"A0","COMPARE":"{compare}","LIMIT":{limit}"#);
    with_next(
        &block("mod:light_sensor:when_level", compare, &fields, ""),
        blocks,
    )
}

pub(crate) fn show(line: u8, value: &str) -> String {
    let fields = format!(r#""SOCKET":"I2C","LINE":"{line}""#);
    block("mod:lcd_rgb:show", "show", &fields, &slot("TEXT", value))
}

pub(crate) fn clear_screen() -> String {
    block("mod:lcd_rgb:clear", "clear", r#""SOCKET":"I2C""#, "")
}

pub(crate) fn screen_color(red: f64, green: f64, blue: f64) -> String {
    let inputs = format!(
        "{},{},{}",
        number("RED", red),
        number("GREEN", green),
        number("BLUE", blue)
    );
    block("mod:lcd_rgb:color", "color", r#""SOCKET":"I2C""#, &inputs)
}

/// Sets an LED of the ring on PWM, given as a block, to a color.
pub(crate) fn set_led(led: &str, red: f64, green: f64, blue: f64) -> String {
    let inputs = format!(
        "{},{},{},{}",
        slot("LED", led),
        number("RED", red),
        number("GREEN", green),
        number("BLUE", blue)
    );
    block("mod:led_strip:set_led", "led", r#""SOCKET":"PWM""#, &inputs)
}

/// Sets every LED of the ring on PWM to a color.
pub(crate) fn set_all_leds(red: f64, green: f64, blue: f64) -> String {
    let inputs = format!(
        "{},{},{}",
        number("RED", red),
        number("GREEN", green),
        number("BLUE", blue)
    );
    block("mod:led_strip:set_all", "all", r#""SOCKET":"PWM""#, &inputs)
}

/// Turns the ring on PWM off.
pub(crate) fn leds_off() -> String {
    block("mod:led_strip:off", "off", r#""SOCKET":"PWM""#, "")
}

pub(crate) fn turn_servo(degrees: &str) -> String {
    block(
        "mod:servo:turn",
        "servo",
        r#""SOCKET":"PWM""#,
        &slot("DEGREES", degrees),
    )
}

pub(crate) fn light_level() -> String {
    block("mod:light_sensor:level", "level", r#""SOCKET":"A0""#, "")
}

pub(crate) fn broadcast(message: &str) -> String {
    block(
        "zonk_broadcast",
        "send",
        &format!(r#""MESSAGE":{{"id":"{message}"}}"#),
        "",
    )
}

pub(crate) fn broadcast_wait(message: &str) -> String {
    block(
        "zonk_broadcast_wait",
        "send",
        &format!(r#""MESSAGE":{{"id":"{message}"}}"#),
        "",
    )
}

pub(crate) fn wait(seconds: f64) -> String {
    block("zonk_wait", "wait", "", &number("SECONDS", seconds))
}

pub(crate) fn print(text: &str) -> String {
    let shadow = block("zonk_text", "t", &format!(r#""TEXT":"{text}""#), "");
    block("zonk_print", "print", "", &slot("TEXT", &shadow))
}

/// A block that gives these words, longer than one text block may hold, as two text blocks
/// joined together.
pub(crate) fn long_text(words: &str) -> String {
    let half = words.chars().count() / 2;
    let left: String = words.chars().take(half).collect();
    let right: String = words.chars().skip(half).collect();
    let text = |id: &str, words: &str| block("zonk_text", id, &format!(r#""TEXT":"{words}""#), "");
    let inputs = format!(
        "{},{}",
        slot("A", &text("left", &left)),
        slot("B", &text("right", &right))
    );
    block("zonk_join", "join", "", &inputs)
}

pub(crate) fn light(state: &str) -> String {
    let fields = format!(r#""SOCKET":"D16","STATE":"{state}""#);
    block("mod:led_button:set_light", "light", &fields, "")
}

pub(crate) fn note(name: &str, seconds: f64) -> String {
    let fields = format!(r#""SOCKET":"D5","NOTE":"{name}""#);
    block(
        "mod:buzzer:play_note",
        "note",
        &fields,
        &number("SECONDS", seconds),
    )
}

pub(crate) fn buzzer(kind: &str, fields: &str) -> String {
    block(
        &format!("mod:buzzer:{kind}"),
        "buzzer",
        &format!(r#""SOCKET":"D5"{fields}"#),
        "",
    )
}

pub(crate) fn stop(what: &str) -> String {
    block("zonk_stop", "stop", &format!(r#""WHAT":"{what}""#), "")
}

pub(crate) fn around(kind: &str, blocks: &[String]) -> String {
    let (first, rest) = blocks.split_first().unwrap();
    block(kind, kind, "", &slot("DO", &with_next(first, rest)))
}

pub(crate) fn two(kind: &str, op: &str, left: f64, right: f64) -> String {
    let inputs = format!("{},{}", number("A", left), number("B", right));
    block(kind, "two", &format!(r#""OP":"{op}""#), &inputs)
}

pub(crate) fn set(name: &str, value: &str) -> String {
    let fields = format!(r#""VAR":{{"id":"{name}"}}"#);
    block("variables_set", "set", &fields, &slot("VALUE", value))
}

pub(crate) fn distance(unit: &str) -> String {
    let fields = format!(r#""SOCKET":"D22","UNIT":"{unit}""#);
    block("mod:distance:distance", "distance", &fields, "")
}

pub(crate) fn no_echo() -> ZonkError {
    let socket = "D22".into();
    HardwareError::SensorNoEcho { socket, misses: 3 }.into()
}

/// Runs a started stack for a minute and returns what it wrote.
pub(crate) fn written(blocks: &[String]) -> Vec<String> {
    let mut bench = Bench::new(&[when_started(blocks)]);
    assert_eq!(bench.until(60_000), Next::Finished);
    assert_eq!(bench.problems(), Vec::<String>::new());
    bench.lines().into_iter().map(String::from).collect()
}

/// A block with its slots filled by other blocks.
pub(crate) fn with(kind: &str, id: &str, fields: &str, slots: &[(&str, &str)]) -> String {
    let slots: Vec<_> = slots
        .iter()
        .map(|(name, inside)| slot(name, inside))
        .collect();
    block(kind, id, fields, &slots.join(","))
}

/// Adds 1 to the variable `n`.
pub(crate) fn change_n() -> String {
    zonk_engine::fixtures::change("n", 1.0)
}

/// A number block.
pub(crate) fn num(value: f64) -> String {
    block("zonk_number", "n", &format!(r#""NUM":{value}"#), "")
}

/// A started stack in a project with these variables and their types.
pub(crate) fn with_variables(variables: &[(&str, &str)], blocks: &[String]) -> Bench {
    let variables: Vec<_> = variables
        .iter()
        .map(|(id, kind)| format!(r#"{{"id":"{id}","name":"{id}","type":"{kind}"}}"#))
        .collect();
    let text = project(&[when_started(blocks)]).replacen(
        '{',
        &format!(r#"{{"variables":[{}],"#, variables.join(",")),
        1,
    );
    Bench::from_text(&text)
}

pub(crate) fn air(kind: &str, fields: &str) -> String {
    let fields = format!(r#""SOCKET":"D5"{fields}"#);
    block(&format!("mod:temp_humidity:{kind}"), kind, &fields, "")
}

/// A project that goes step by step from the start.
pub(crate) fn stepping(stacks: &[String]) -> Bench {
    let mut bench = Bench::new(stacks);
    bench.run.step();
    bench
}

pub(crate) fn named(kind: &str, id: &str, inputs: &str) -> String {
    block(kind, id, "", inputs)
}

/// Presses Step until the project ends. Gives the block that was next each time.
pub(crate) fn blocks_in_order(bench: &mut Bench, most: usize) -> Vec<String> {
    let mut order = Vec::new();
    for _ in 0..most {
        if bench.until(60_000) != Next::Paused {
            break;
        }
        order.push(bench.run.next_block().unwrap());
        bench.run.step();
    }
    order
}

/// A project whose variable `c` is called "count".
pub(crate) fn with_count(stacks: &[String]) -> Bench {
    let variables = r#"[{"id":"c","name":"count","type":"Number"}]"#;
    let stacks = stacks.join(",");
    Bench::from_text(&format!(
        r#"{{"variables":{variables},"blocks":{{"blocks":[{stacks}]}}}}"#
    ))
}

pub(crate) fn breakpoints(blocks: &[&str]) -> BTreeSet<String> {
    blocks.iter().map(|&block| block.to_owned()).collect()
}

/// Logs 1 + 2 × 3, from blocks named `sum` and `times`.
pub(crate) fn sum() -> String {
    let times = block(
        "zonk_math",
        "times",
        r#""OP":"times""#,
        &format!("{},{}", number("A", 2.0), number("B", 3.0)),
    );
    let inputs = format!("{},{}", number("A", 1.0), slot("B", &times));
    log_value(&block("zonk_math", "sum", r#""OP":"plus""#, &inputs))
}

pub(crate) fn slow(bench: &mut Bench, seconds: f64) {
    bench.run.set_slow(Some(Duration::from_secs_f64(seconds)));
}
