//! Something on or off, such as a light or a relay.

use serde::Deserialize;
use zonk_board::{Board, HardwareError, Output, Place, SocketKind, Wire};
use zonk_engine::{
    Act, Choice, Command, Do, Field, Give, Input, InputKind, Morse, Param, Pattern, Places,
    Reading, Slot, Type, Undo, Value,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, settings, wire, wrong_part};
use crate::error::Fault;

/// On or off.
pub(crate) const ON_OFF: Slot = Slot::Input(Input {
    name: "on_off",
    field: "STATE",
    kind: InputKind::Choice(&[
        Choice {
            shown: "on",
            id: "on",
            value: Value::Boolean(true),
        },
        Choice {
            shown: "off",
            id: "off",
            value: Value::Boolean(false),
        },
    ]),
});

pub(crate) const DRIVER: Driver = Driver {
    kind: "digital_out",
    socket: SocketKind::Digital,
    readings: &[Field {
        name: "on",
        kind: Type::Boolean,
        shown: &[],
        range: None,
    }],
    commands: &[Command {
        name: "set",
        takes: &[Param {
            kind: Type::Boolean,
            range: None,
            places: Places::Exact,
        }],
        undo: Some(Undo {
            command: "set",
            values: &[Value::Boolean(false)],
        }),
    }],
    actions: &[
        (
            "set",
            Pattern::Do(Do { command: "set" }),
            &[Slot::Socket, ON_OFF],
        ),
        (
            "morse",
            Pattern::Morse(Morse {
                command: "set",
                values: &[Value::Boolean(true)],
            }),
            &[Slot::Code, Slot::Socket],
        ),
        (
            "is_on",
            Pattern::Give(Give {
                field: 0,
                gives: Type::Boolean,
                changed_by: None,
                places: Places::Exact,
            }),
            &[Slot::Socket],
        ),
    ],
    standard: &[],
    read,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    pin: u8,
}

#[derive(Debug)]
struct DigitalOut {
    wire: Wire,
}

fn read(name: &str, table: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    let file: File = settings(name, table)?;
    Ok(Box::new(DigitalOut {
        wire: wire(name, file.pin)?,
    }))
}

impl Signal for DigitalOut {
    fn wire(&self) -> Wire {
        self.wire
    }

    fn connect(
        &self,
        board: &dyn Board,
        place: &Place,
        socket: String,
    ) -> Result<Box<dyn Part>, HardwareError> {
        Ok(Box::new(Connected {
            output: board.output(place)?,
            socket,
        }))
    }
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
        match act.command {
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
