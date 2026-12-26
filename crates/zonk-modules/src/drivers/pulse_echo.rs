//! An ultrasonic distance sensor, which times an echo to measure centimeters.

use std::borrow::Cow::Borrowed;

use zonk_board::{Board, FURTHEST_CM, HardwareError, Place, Sensor, SocketKind};
use zonk_engine::{
    Act, Change, Compare, Field, Give, Pattern, Places, Reading, Shown, Slot, Span, Type, Unit,
    Units, Watch, When,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, one_pin, wrong_part};

/// Centimeters into inches: 2.54 centimeters are in one.
const INCHES: Change = Change {
    times: 1.0,
    over: 2.54,
    plus: 0.0,
};

/// The unit a distance is given in. The sensor reads centimeters.
const UNIT: Slot = Slot::Units(Units {
    name: Borrowed("unit"),
    field: Borrowed("UNIT"),
    units: Borrowed(&[
        Unit {
            id: Borrowed("cm"),
            shown: Borrowed("cm"),
            change: None,
        },
        Unit {
            id: Borrowed("in"),
            shown: Borrowed("inches"),
            change: Some(INCHES),
        },
    ]),
});

pub(crate) const DRIVER: Driver = Driver {
    kind: Borrowed("pulse_echo"),
    socket: SocketKind::Digital,
    readings: Borrowed(&[Field {
        name: Borrowed("centimeters"),
        kind: Type::Number,
        shown: Borrowed(&[
            Shown {
                change: None,
                places: Places::Tenths,
                unit: Borrowed("cm"),
                label: None,
            },
            Shown {
                change: Some(INCHES),
                places: Places::Tenths,
                unit: Borrowed("inches"),
                label: None,
            },
        ]),
        // Something must move 2 cm further away before it can come closer again.
        range: Some(Span {
            least: 0,
            most: FURTHEST_CM as i32,
            rearm: 2,
        }),
    }]),
    commands: Borrowed(&[]),
    actions: Borrowed(&[
        (
            Borrowed("distance"),
            Pattern::Give(Give {
                field: 0,
                gives: Type::Number,
                places: Places::Tenths,
            }),
            Borrowed(&[Slot::Socket, UNIT]),
        ),
        (
            Borrowed("closer_than"),
            Pattern::When(When {
                field: 0,
                watch: Watch::Passes {
                    compare: Some(Compare::Below),
                    start: 20,
                },
            }),
            Borrowed(&[Slot::Socket, Slot::Limit, UNIT]),
        ),
    ]),
    standard: Borrowed(&[]),
    read: |name, table| one_pin("Ranger", name, table, connect),
};

/// Connects it to the board, at this place, called `socket` in messages.
fn connect(
    board: &dyn Board,
    place: &Place,
    socket: String,
) -> Result<Box<dyn Part>, HardwareError> {
    Ok(Box::new(Connected {
        sensor: board.distance(place)?,
        socket,
    }))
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
