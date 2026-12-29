//! Something switched on and off many times a second, such as a light to dim, in the PWM socket.

use std::borrow::Cow::Borrowed;

use zonk_board::{Board, Dimmer, HardwareError, MOST_PERCENT, Place, SocketKind};
use zonk_engine::{Act, Command, Do, Param, Past, Pattern, Places, Range, Slot, Type, Undo, Value};
use zonk_errors::ZonkError;

use super::{Driver, Part, number_input, one_timed_pin, wrong_part};

/// How much of the time it is on, starting at half, so the first try shows a light that is
/// neither off nor fully on.
const PERCENT: Slot = number_input("percent", "PERCENT", 50.0);

pub(crate) const DRIVER: Driver = Driver {
    kind: Borrowed("pwm_out"),
    socket: SocketKind::Pwm,
    readings: Borrowed(&[]),
    commands: Borrowed(&[Command {
        name: Borrowed("dim"),
        takes: Borrowed(&[Param {
            kind: Type::Number,
            range: Some(Range {
                least: 0.0,
                most: MOST_PERCENT,
                past: Past::Says(Borrowed(zonk_errors::words::PERCENT_PAST_END)),
            }),
            places: Places::Exact,
        }]),
        undo: Some(Undo {
            command: Borrowed("dim"),
            values: Borrowed(&[Value::Number(0.0)]),
        }),
    }]),
    actions: Borrowed(&[(
        Borrowed("dim"),
        Pattern::Do(Do {
            command: Borrowed("dim"),
        }),
        Borrowed(&[Slot::Socket, PERCENT]),
    )]),
    standard: Borrowed(&[]),
    read: |name, table| one_timed_pin("Dimmed", name, table, connect),
};

/// Connects it to the board, at this place, called `socket` in messages.
fn connect(
    board: &dyn Board,
    place: &Place,
    socket: String,
) -> Result<Box<dyn Part>, HardwareError> {
    Ok(Box::new(Connected {
        dimmer: board.dimmer(place)?,
        socket,
    }))
}

struct Connected {
    dimmer: Box<dyn Dimmer>,
    socket: String,
}

impl Part for Connected {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn act(&mut self, act: Act) -> Result<(), ZonkError> {
        match &*act.command {
            "dim" => Ok(self.dimmer.dim(act.number(0)?)?),
            _ => Err(wrong_part(&self.socket)),
        }
    }

    fn make_safe(&mut self) -> Result<(), HardwareError> {
        self.dimmer.dim(0.0)
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;

    use crate::drivers::{
        testing::{connect, numbers, set},
        wrong_part,
    };

    #[test]
    fn it_is_on_part_of_the_time_and_off_when_the_project_is_made_safe() {
        let board = MemoryBoard::new();
        let mut light = connect(&board, "PWM", "type = \"pwm_out\"\npin = 1");
        for percent in [0.0, 50.0, 100.0] {
            light.act(numbers("dim", &[percent])).unwrap();
        }
        assert_eq!(light.act(set(true)), Err(wrong_part("PWM")));
        assert_eq!(light.act(numbers("turn", &[90.0])), Err(wrong_part("PWM")));
        assert_eq!(light.read(), Err(wrong_part("PWM")));
        assert!(!light.is_sensor());
        light.make_safe().unwrap();
        assert_eq!(
            board.told(),
            [
                "PWM 0 percent",
                "PWM 50 percent",
                "PWM 100 percent",
                "PWM 0 percent"
            ]
        );
    }
}
