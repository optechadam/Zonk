//! An ultrasonic distance sensor, which times an echo to measure centimeters.

use serde::Deserialize;
use zonk_board::{Board, FURTHEST_CM, HardwareError, Place, Sensor, SocketKind, Wire};
use zonk_engine::{
    Act, Change, ChangedBy, Compare, Field, Give, Pattern, Places, Reading, Shown, Slot, Span,
    Type, Unit, Watch, When,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, settings, wire, wrong_part};
use crate::error::Fault;

pub(crate) const DRIVER: Driver = Driver {
    kind: "pulse_echo",
    socket: SocketKind::Digital,
    readings: &[Field {
        name: "centimeters",
        kind: Type::Number,
        shown: &[
            Shown {
                change: None,
                places: Places::Tenths,
                unit: "cm",
                label: None,
            },
            Shown {
                change: Some(Change::Length(Unit::Inches)),
                places: Places::Tenths,
                unit: "inches",
                label: None,
            },
        ],
        // Something must move 2 cm further away before it can come closer again.
        range: Some(Span {
            least: 0,
            most: FURTHEST_CM as i32,
            rearm: 2,
        }),
    }],
    commands: &[],
    actions: &[
        (
            "distance",
            Pattern::Give(Give {
                field: 0,
                gives: Type::Number,
                changed_by: Some(ChangedBy::Unit),
                places: Places::Tenths,
            }),
            &[Slot::Socket, Slot::Unit],
        ),
        (
            "closer_than",
            Pattern::When(When {
                field: 0,
                watch: Watch::Passes {
                    compare: Some(Compare::Below),
                    changed_by: Some(ChangedBy::Unit),
                    start: 20,
                },
            }),
            &[Slot::Socket, Slot::Limit, Slot::Unit],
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
struct Ranger {
    wire: Wire,
}

fn read(name: &str, table: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    let file: File = settings(name, table)?;
    Ok(Box::new(Ranger {
        wire: wire(name, file.pin)?,
    }))
}

impl Signal for Ranger {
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
            sensor: board.distance(place)?,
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
        let mut sensor = connect(&board, "D22", "type = \"pulse_echo\"\npin = 1");
        assert!(sensor.is_sensor());
        assert_eq!(sensor.read(), Ok(Reading::NotReady));
        board.set_distance("D22", Ok(Some(42.0)));
        assert_eq!(sensor.read(), Ok(Reading::number(42.0)));
        assert_eq!(sensor.act(set(true)), Err(wrong_part("D22")));
        sensor.make_safe().unwrap();
        assert_eq!(board.told(), Vec::<String>::new());
    }
}
