//! Turns what the engine says about a run into what pages are sent, in `zonk-wire`'s types.

use std::time::Duration;

use zonk_engine::{Call, Doing, Inside, Reading, Value};
use zonk_wire::{
    CallNow, DoingNow, InsideNow, Measured, QuestionNow, StackNow, ValueNow, VariableNow,
};

/// What a sensor's reading measured. `None` if it hasn't one yet.
pub(crate) const fn measured(reading: Reading) -> Option<Measured> {
    match reading {
        Reading::NotReady => None,
        Reading::On(on) => Some(Measured::On(on)),
        Reading::Distance(centimeters) => Some(Measured::Centimeters(centimeters)),
        Reading::Level(level) => Some(Measured::Level(level)),
        Reading::Air { celsius, humidity } => Some(Measured::Air { celsius, humidity }),
    }
}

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
