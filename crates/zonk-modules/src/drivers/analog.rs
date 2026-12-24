//! A level from 0 to 100, in an analog socket, such as a light sensor or a knob.

use serde::Deserialize;
use zonk_board::{Board, HIGHEST_LEVEL, HardwareError, Place, Sensor, SocketKind, Wire};
use zonk_engine::{
    Act, Drawer, Field, Give, Pattern, Places, Reading, Shown, Slot, Span, Type, Watch, When,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, StandardBlock, settings, wire, wrong_part};
use crate::error::Fault;

pub(crate) const DRIVER: Driver = Driver {
    kind: "analog",
    socket: SocketKind::Analog,
    readings: &[Field {
        name: "level",
        kind: Type::Number,
        shown: &[Shown {
            change: None,
            places: Places::Whole,
            unit: "",
            label: Some("level"),
        }],
        // A level must go back 2 past a limit before its event can happen again.
        range: Some(Span {
            least: 0,
            most: HIGHEST_LEVEL as i32,
            rearm: 2,
        }),
    }],
    commands: &[],
    actions: &[
        (
            "level",
            Pattern::Give(Give {
                field: 0,
                gives: Type::Number,
                changed_by: None,
                places: Places::Whole,
            }),
            &[Slot::Socket],
        ),
        (
            "passes",
            Pattern::When(When {
                field: 0,
                watch: Watch::Passes {
                    compare: None,
                    changed_by: None,
                    start: 50,
                },
            }),
            &[Slot::Socket, Slot::Compare, Slot::Limit],
        ),
    ],
    // Named after the part, such as "light level", so each sensor's blocks read as its own.
    standard: &[
        StandardBlock {
            id: "when_level",
            drawer: Drawer::Events,
            text: "when {part} level {socket} {compare} {limit}",
            action: "passes",
        },
        StandardBlock {
            id: "level",
            drawer: Drawer::Sensors,
            text: "{part} level {socket}",
            action: "level",
        },
    ],
    read,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    pin: u8,
}

#[derive(Debug)]
struct Analog {
    wire: Wire,
}

fn read(name: &str, table: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    let file: File = settings(name, table)?;
    Ok(Box::new(Analog {
        wire: wire(name, file.pin)?,
    }))
}

impl Signal for Analog {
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
            sensor: board.analog(place)?,
            socket,
        }))
    }
}

struct Connected {
    sensor: Box<dyn Sensor<f64>>,
    socket: String,
}

impl Part for Connected {
    fn socket(&self) -> &str {
        &self.socket
    }

    fn act(&mut self, _act: Act) -> Result<(), ZonkError> {
        Err(wrong_part(&self.socket))
    }

    fn read(&mut self) -> Result<Reading, ZonkError> {
        let latest = self.sensor.latest()?;
        Ok(latest.map_or(Reading::NotReady, Reading::number))
    }

    fn is_sensor(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;

    use super::*;
    use crate::drivers::testing::{connect, set};

    #[test]
    fn it_is_not_ready_until_it_has_a_reading_and_can_be_told_nothing() {
        let board = MemoryBoard::new();
        let mut sensor = connect(&board, "A0", "type = \"analog\"\npin = 1");
        assert!(sensor.is_sensor());
        assert_eq!(sensor.read(), Ok(Reading::NotReady));
        board.set_level("A0", Ok(Some(63.0)));
        assert_eq!(sensor.read(), Ok(Reading::number(63.0)));
        assert_eq!(sensor.act(set(true)), Err(wrong_part("A0")));
        sensor.make_safe().unwrap();
        assert_eq!(board.told(), Vec::<String>::new());
    }
}
