//! Turns what the engine says about a run into what pages are sent, in `zonk-wire`'s types.

use std::time::Duration;

use zonk_engine::{Call, Doing, Inside, Reading, Value};
use zonk_wire::{
    CallNow, DoingNow, InsideNow, QuestionNow, Shown, StackNow, ValueNow, VariableNow,
};

/// A sensor's reading, ready to show: distances in centimeters and inches, temperatures in
/// degrees Celsius and Fahrenheit. Empty if it hasn't one yet.
pub(crate) fn shown(reading: Reading) -> Vec<Shown> {
    let tenths = |number: f64| format!("{number:.1}");
    let whole = |number: f64| format!("{:.0}", number.round());
    match reading {
        Reading::NotReady => Vec::new(),
        Reading::On(on) => vec![Shown::new(if on { "on" } else { "off" }.into(), "")],
        Reading::Level(level) => vec![Shown::new(whole(level), "").labeled("level")],
        Reading::Distance(centimeters) => vec![
            Shown::new(tenths(centimeters), "cm"),
            Shown::new(tenths(centimeters / CENTIMETERS_IN_AN_INCH), "inches"),
        ],
        Reading::Air { celsius, humidity } => vec![
            Shown::new(tenths(celsius), "°C"),
            Shown::new(tenths(celsius.mul_add(1.8, 32.0)), "°F"),
            Shown::new(whole(humidity), "%").labeled("humidity"),
        ],
    }
}

const CENTIMETERS_IN_AN_INCH: f64 = 2.54;

fn value_now(value: Value) -> ValueNow {
    match value {
        Value::Number(number) => ValueNow::Number(number),
        Value::String(text) => ValueNow::String(text),
        Value::Boolean(truth) => ValueNow::Boolean(truth),
    }
}

fn variable_now((name, value): (String, Value)) -> VariableNow {
    VariableNow {
        name,
        value: value_now(value),
    }
}

fn call_now(call: Call) -> CallNow {
    CallNow {
        function: call.function,
        block: call.block,
        inputs: call.inputs.into_iter().map(variable_now).collect(),
    }
}

/// What a project holds and what each stack is doing, for the debugger.
pub(crate) fn inside_now(inside: Inside) -> InsideNow {
    let tenths = |left: Duration| Some((left.as_secs_f64() * 10.0).round() / 10.0);
    InsideNow {
        paused: inside.paused,
        next_block: inside.next_block,
        variables: inside.variables.into_iter().map(variable_now).collect(),
        stacks: inside
            .stacks
            .into_iter()
            .map(|stack| {
                let (doing, seconds_left) = match stack.doing {
                    Doing::NotRunning => (DoingNow::NotRunning, None),
                    Doing::Running => (DoingNow::Running, None),
                    Doing::Paused => (DoingNow::Paused, None),
                    Doing::Waiting(left) => (DoingNow::Waiting, tenths(left)),
                    Doing::Sound(left) => (DoingNow::Sound, tenths(left)),
                    Doing::WaitingForStacks => (DoingNow::WaitingForStacks, None),
                    Doing::Asking => (DoingNow::Asking, None),
                };
                StackNow {
                    top: stack.top,
                    doing,
                    seconds_left,
                    block: stack.block,
                    calls: stack.calls.into_iter().map(call_now).collect(),
                }
            })
            .collect(),
        timer: (inside.timer.as_secs_f64() * 100.0).round() / 100.0,
        slow: inside
            .slow
            .map(|gap| (gap.as_secs_f64() * 100.0).round() / 100.0),
        can_step_out: inside.can_step_out,
        asking: inside.asking.map(|question| QuestionNow {
            text: question.text,
            number: question.number,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words a page shows: a space before a unit that is a word, none before a symbol.
    fn words(reading: Reading) -> Vec<String> {
        let shown = shown(reading).into_iter();
        shown
            .map(|part| {
                let gap = if part.unit.starts_with(char::is_alphabetic) {
                    " "
                } else {
                    ""
                };
                let value = format!("{}{gap}{}", part.value, part.unit);
                [part.label, value]
                    .into_iter()
                    .filter(|word| !word.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    #[test]
    fn each_reading_is_shown_in_words_with_its_units_worked_out() {
        assert!(words(Reading::NotReady).is_empty());
        assert_eq!(words(Reading::On(true)), ["on"]);
        assert_eq!(words(Reading::On(false)), ["off"]);
        assert_eq!(words(Reading::Level(62.5)), ["level 63"]);
        assert_eq!(words(Reading::Distance(25.4)), ["25.4 cm", "10.0 inches"]);
        let air = Reading::Air {
            celsius: 22.5,
            humidity: 41.4,
        };
        assert_eq!(words(air), ["22.5°C", "72.5°F", "humidity 41%"]);
        let cold = Reading::Air {
            celsius: -40.0,
            humidity: 0.0,
        };
        assert_eq!(words(cold), ["-40.0°C", "-40.0°F", "humidity 0%"]);
    }
}
