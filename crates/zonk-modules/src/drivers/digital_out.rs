//! Something on or off, such as a light or a relay.

use std::borrow::Cow::Borrowed;

use zonk_board::{Board, HardwareError, Output, Place, SocketKind};
use zonk_engine::{
    Act, Choice, Command, Do, Field, Give, Input, InputKind, Morse, Param, Pattern, Places,
    Reading, Slot, Type, Undo, Value,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, one_pin, wrong_part};

/// On or off.
pub(crate) const ON_OFF: Slot = Slot::Input(Input {
    name: Borrowed("on_off"),
    field: Borrowed("STATE"),
    kind: InputKind::Choice(Borrowed(&[
        Choice {
            shown: Borrowed("on"),
            id: Borrowed("on"),
            value: Value::Boolean(true),
        },
        Choice {
            shown: Borrowed("off"),
            id: Borrowed("off"),
            value: Value::Boolean(false),
        },
    ])),
});

pub(crate) const DRIVER: Driver = Driver {
    kind: Borrowed("digital_out"),
    socket: SocketKind::Digital,
    readings: Borrowed(&[Field {
        name: Borrowed("on"),
        kind: Type::Boolean,
        shown: Borrowed(&[]),
        range: None,
    }]),
    commands: Borrowed(&[Command {
        name: Borrowed("set"),
        takes: Borrowed(&[Param {
            kind: Type::Boolean,
            range: None,
            places: Places::Exact,
        }]),
        undo: Some(Undo {
            command: Borrowed("set"),
            values: Borrowed(&[Value::Boolean(false)]),
        }),
    }]),
    actions: Borrowed(&[
        (
            Borrowed("set"),
            Pattern::Do(Do {
                command: Borrowed("set"),
            }),
            Borrowed(&[Slot::Socket, ON_OFF]),
        ),
        (
            Borrowed("morse"),
            Pattern::Morse(Morse {
                command: Borrowed("set"),
                values: Borrowed(&[Value::Boolean(true)]),
            }),
            Borrowed(&[Slot::Code, Slot::Socket]),
        ),
        (
            Borrowed("is_on"),
            Pattern::Give(Give {
                field: 0,
                gives: Type::Boolean,
                places: Places::Exact,
            }),
            Borrowed(&[Slot::Socket]),
        ),
    ]),
    standard: Borrowed(&[]),
    read: |name, table| one_pin("DigitalOut", name, table, connect),
};

/// Connects it to the board, at this place, called `socket` in messages.
fn connect(
    board: &dyn Board,
    place: &Place,
    socket: String,
) -> Result<Box<dyn Part>, HardwareError> {
    Ok(Box::new(Connected {
        output: board.output(place)?,
        socket,
    }))
}

struct Connected {
    output: Box<dyn Output>,
    socket: String,
}

impl Part for Connected {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn act(&mut self, act: Act) -> Result<(), ZonkError> {
        match &*act.command {
            "set" => Ok(self.output.set(act.truth(0)?)?),
            _ => Err(wrong_part(&self.socket)),
        }
    }

    /// Reads its pin back, so it says whether the pin is on, not whether a light is plugged in.
    fn read(&mut self) -> Result<Reading, ZonkError> {
        Ok(Reading::truth(self.output.is_on()?))
    }

    fn make_safe(&mut self) -> Result<(), HardwareError> {
        self.output.set(false)
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;

    use super::*;
    use crate::drivers::testing::{connect, numbers, set};

    #[test]
    fn it_turns_on_and_off_reads_its_pin_back_and_goes_off_when_made_safe() {
        let board = MemoryBoard::new();
        let mut light = connect(&board, "D16", "type = \"digital_out\"\npin = 1");
        assert_eq!(light.read(), Ok(Reading::truth(false)));
        light.act(set(true)).unwrap();
        assert_eq!(light.read(), Ok(Reading::truth(true)));
        assert!(
            !light.is_sensor(),
            "an output isn't a sensor, though it reads back"
        );
        assert_eq!(light.act(numbers("tone", &[440.0])), Err(wrong_part("D16")));
        light.make_safe().unwrap();
        assert_eq!(board.told(), ["D16 on", "D16 off"]);
    }
}
