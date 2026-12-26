//! Turns what the engine says about a run into what pages are sent, in `zonk-wire`'s types.

use std::time::Duration;

use zonk_engine::{Call, Doing, Field, Inside, Items, Listed, Places, Reading, Value};
use zonk_wire::{
    CallNow, DoingNow, InsideNow, QuestionNow, Shown, StackNow, ValueNow, VariableNow,
};

/// A sensor's reading, ready to show as its driver declares each reading: distances in
/// centimeters and inches, temperatures in degrees Celsius and Fahrenheit. Empty if it hasn't one
/// yet.
pub(crate) fn shown(reading: &Reading, fields: &[Field]) -> Vec<Shown> {
    let Reading::Ready(values) = reading else {
        return Vec::new();
    };
    let each = values.iter().zip(fields);
    each.flat_map(|(value, field)| match value {
        Value::Boolean(on) => vec![Shown::new(if *on { "on" } else { "off" }.into(), "")],
        Value::Number(number) => field
            .shown
            .iter()
            .map(|way| {
                let number = way.change.map_or(*number, |change| change.of(*number));
                let text = match way.places {
                    Places::Whole => format!("{:.0}", number.round()),
                    Places::Tenths => format!("{number:.1}"),
                    Places::Exact => Value::Number(number).to_string(),
                };
                let shown = Shown::new(text, &way.unit);
                match &way.label {
                    Some(label) => shown.labeled(label),
                    None => shown,
                }
            })
            .collect(),
        Value::String(text) => vec![Shown::new(text.clone(), "")],
        // No driver can declare a reading that is a list, so this is only for completeness.
        Value::List(list) => vec![Shown::new(list.to_string(), "")],
    })
    .collect()
}

fn value_now(value: Value) -> ValueNow {
    match value {
        Value::Number(number) => ValueNow::Number(number),
        Value::String(text) => ValueNow::String(text),
        Value::Boolean(truth) => ValueNow::Boolean(truth),
        Value::List(list) => match list.items() {
            Items::Numbers(items) => ValueNow::ListOfNumbers(items.to_vec()),
            Items::Strings(items) => ValueNow::ListOfStrings(items.to_vec()),
            Items::Booleans(items) => ValueNow::ListOfBooleans(items.to_vec()),
        },
    }
}

fn variable_now((name, value): (String, Value)) -> VariableNow {
    VariableNow {
        name,
        value: value_now(value),
        touched: None,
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
    let mut variables: Vec<VariableNow> = inside.variables.into_iter().map(variable_now).collect();
    for touched in inside.stacks.iter().filter_map(|stack| stack.touched) {
        if let Listed::Variable(place) = touched.list
            && let Some(variable) = variables.get_mut(place)
        {
            variable.touched = Some(touched.position);
        }
    }
    InsideNow {
        paused: inside.paused,
        next_block: inside.next_block,
        variables,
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
                let mut calls: Vec<CallNow> = stack.calls.into_iter().map(call_now).collect();
                // An input is in the innermost function, which is the first call.
                if let Some(touched) = stack.touched
                    && let Listed::Input(place) = touched.list
                    && let Some(input) = calls
                        .first_mut()
                        .and_then(|call| call.inputs.get_mut(place))
                {
                    input.touched = Some(touched.position);
                }
                StackNow {
                    top: stack.top,
                    doing,
                    seconds_left,
                    block: stack.block,
                    calls,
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

    /// The readings a driver declares, as the module with this signal uses them.
    fn fields(module: &str, signal: &str) -> Vec<Field> {
        let board = zonk_board::MemoryBoard::new();
        let modules = zonk_modules::Modules::read(&[], &zonk_board::Board::sockets(&board));
        modules.signal(module, signal).unwrap().0.readings.to_vec()
    }

    /// The words a page shows: a space before a unit that is a word, none before a symbol.
    fn words(reading: &Reading, fields: &[Field]) -> Vec<String> {
        let shown = shown(reading, fields).into_iter();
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
        let button = fields("led_button", "button");
        assert!(words(&Reading::NotReady, &button).is_empty());
        assert_eq!(words(&Reading::truth(true), &button), ["on"]);
        assert_eq!(words(&Reading::truth(false), &button), ["off"]);
        let light = fields("light_sensor", "light");
        assert_eq!(words(&Reading::number(62.5), &light), ["level 63"]);
        let echo = fields("distance", "echo");
        assert_eq!(
            words(&Reading::number(25.4), &echo),
            ["25.4 cm", "10.0 inches"]
        );
        let air = fields("temp_humidity", "air");
        assert_eq!(
            words(&Reading::number_list(&[22.5, 41.4]), &air),
            ["22.5°C", "72.5°F", "humidity 41%"]
        );
        assert_eq!(
            words(&Reading::number_list(&[-40.0, 0.0]), &air),
            ["-40.0°C", "-40.0°F", "humidity 0%"]
        );
    }

    #[test]
    fn a_list_is_sent_with_its_item_type_and_its_items_in_order() {
        use zonk_engine::{Item, List};

        let list = |item, values: &[Value]| Value::List(List::of(item, values).unwrap());
        let numbers = list(Item::Number, &[Value::Number(3.0), Value::Number(1.5)]);
        assert_eq!(
            value_now(numbers.clone()),
            ValueNow::ListOfNumbers(vec![3.0, 1.5])
        );
        assert_eq!(
            value_now(list(Item::String, &[Value::String("R".into())])),
            ValueNow::ListOfStrings(vec!["R".into()])
        );
        assert_eq!(
            value_now(list(
                Item::Boolean,
                &[Value::Boolean(true), Value::Boolean(false)]
            )),
            ValueNow::ListOfBooleans(vec![true, false])
        );
        assert_eq!(
            value_now(list(Item::Boolean, &[])),
            ValueNow::ListOfBooleans(Vec::new())
        );
        let sent = variable_now(("scores".into(), numbers.clone()));
        assert_eq!(sent.name, "scores");
        assert_eq!(
            words(&Reading::Ready(vec![numbers]), &[]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_item_a_block_touched_is_marked_on_its_variable_or_input() {
        use zonk_engine::{Item, List, Stack, Touched};

        let list =
            Value::List(List::of(Item::Number, &[Value::Number(1.0), Value::Number(2.0)]).unwrap());
        let stack = |touched, calls| Stack {
            top: "top".into(),
            doing: Doing::Paused,
            block: None,
            calls,
            touched,
        };
        let call = |function: &str| Call {
            function: function.into(),
            block: "call".into(),
            inputs: vec![
                ("times".into(), Value::Number(2.0)),
                ("from".into(), list.clone()),
            ],
        };
        let touched = |list, position| Some(Touched { list, position });
        let inside = Inside {
            paused: true,
            next_block: None,
            variables: vec![
                ("count".into(), Value::Number(0.0)),
                ("scores".into(), list.clone()),
            ],
            stacks: vec![
                stack(touched(Listed::Variable(1), 1), Vec::new()),
                stack(
                    touched(Listed::Input(1), 0),
                    vec![call("inner"), call("outer")],
                ),
                // A place that isn't there marks nothing.
                stack(touched(Listed::Variable(9), 0), Vec::new()),
                stack(touched(Listed::Input(9), 0), vec![call("inner")]),
                stack(touched(Listed::Input(0), 0), Vec::new()),
                stack(None, vec![call("inner")]),
            ],
            timer: Duration::ZERO,
            slow: None,
            can_step_out: false,
            asking: None,
        };
        let now = inside_now(inside);
        let marks: Vec<_> = now
            .variables
            .iter()
            .map(|variable| variable.touched)
            .collect();
        assert_eq!(marks, [None, Some(1)]);
        let inputs = |stack: usize, call: usize| -> Vec<_> {
            let call = &now.stacks[stack].calls[call];
            call.inputs.iter().map(|input| input.touched).collect()
        };
        assert_eq!(inputs(1, 0), [None, Some(0)]);
        assert_eq!(inputs(1, 1), [None, None], "only the innermost function");
        assert_eq!(inputs(3, 0), [None, None]);
        assert_eq!(inputs(5, 0), [None, None]);
    }

    #[test]
    fn a_number_shown_as_it_is_or_a_string_is_shown_plainly() {
        use std::borrow::Cow::Borrowed;

        const EXACT: [Field; 1] = [Field {
            name: Borrowed("count"),
            kind: zonk_engine::Type::Number,
            shown: Borrowed(&[zonk_engine::Shown {
                change: None,
                places: Places::Exact,
                unit: Borrowed(""),
                label: Some(Borrowed("count")),
            }]),
            range: None,
        }];
        assert_eq!(words(&Reading::number(2.25), &EXACT), ["count 2.25"]);
        let named = Reading::Ready(vec![Value::String("north".into())]);
        assert_eq!(words(&named, &EXACT), ["north"]);
        assert!(
            words(&Reading::number(3.0), &[]).is_empty(),
            "a reading nobody declared isn't shown"
        );
    }
}
