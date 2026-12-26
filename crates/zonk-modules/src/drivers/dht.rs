//! A DHT11 temperature and humidity sensor, which sends its readings as pulses on one wire.

use std::borrow::Cow::Borrowed;

use zonk_board::{Air, Board, HardwareError, Place, Sensor, SocketKind};
use zonk_engine::{
    Act, Change, Field, Give, Pattern, Places, Reading, Shown, Slot, Span, Type, Unit, Units,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, one_pin, wrong_part};

/// Degrees Celsius into Fahrenheit.
const FAHRENHEIT: Change = Change {
    times: 1.8,
    over: 1.0,
    plus: 32.0,
};

/// The scale a temperature is given in. The sensor reads degrees Celsius.
const SCALE: Slot = Slot::Units(Units {
    name: Borrowed("scale"),
    field: Borrowed("SCALE"),
    units: Borrowed(&[
        Unit {
            id: Borrowed("C"),
            shown: Borrowed("°C"),
            change: None,
        },
        Unit {
            id: Borrowed("F"),
            shown: Borrowed("°F"),
            change: Some(FAHRENHEIT),
        },
    ]),
});

pub(crate) const DRIVER: Driver = Driver {
    kind: Borrowed("dht"),
    socket: SocketKind::Digital,
    readings: Borrowed(&[
        Field {
            name: Borrowed("celsius"),
            kind: Type::Number,
            shown: Borrowed(&[
                Shown {
                    change: None,
                    places: Places::Tenths,
                    unit: Borrowed("°C"),
                    label: None,
                },
                Shown {
                    change: Some(FAHRENHEIT),
                    places: Places::Tenths,
                    unit: Borrowed("°F"),
                    label: None,
                },
            ]),
            // What a DHT11 measures.
            range: Some(Span {
                least: 0,
                most: 50,
                rearm: 1,
            }),
        },
        Field {
            name: Borrowed("humidity"),
            kind: Type::Number,
            shown: Borrowed(&[Shown {
                change: None,
                places: Places::Whole,
                unit: Borrowed("%"),
                label: Some(Borrowed("humidity")),
            }]),
            range: Some(Span {
                least: 0,
                most: 100,
                rearm: 2,
            }),
        },
    ]),
    commands: Borrowed(&[]),
    actions: Borrowed(&[
        (
            Borrowed("temperature"),
            Pattern::Give(Give {
                field: 0,
                gives: Type::Number,
                places: Places::Tenths,
            }),
            Borrowed(&[Slot::Socket, SCALE]),
        ),
        (
            Borrowed("humidity"),
            Pattern::Give(Give {
                field: 1,
                gives: Type::Number,
                places: Places::Whole,
            }),
            Borrowed(&[Slot::Socket]),
        ),
    ]),
    standard: Borrowed(&[]),
    read: |name, table| one_pin("Climate", name, table, connect),
};

/// Connects it to the board, at this place, called `socket` in messages.
fn connect(
    board: &dyn Board,
    place: &Place,
    socket: String,
) -> Result<Box<dyn Part>, HardwareError> {
    Ok(Box::new(Connected {
        sensor: board.climate(place)?,
        socket,
    }))
}

struct Connected {
    sensor: Box<dyn Sensor<Air>>,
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
        Ok(
            latest.map_or(Reading::NotReady, |Air { celsius, humidity }| {
                Reading::number_list(&[celsius, humidity])
            }),
        )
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
    fn it_is_not_ready_until_it_has_both_readings_and_can_be_told_nothing() {
        let board = MemoryBoard::new();
        let mut air = connect(&board, "D18", "type = \"dht\"\npin = 1");
        assert!(air.is_sensor());
        assert_eq!(air.read(), Ok(Reading::NotReady));
        let reading = Air {
            celsius: 19.5,
            humidity: 52.0,
        };
        board.set_air("D18", Ok(Some(reading)));
        assert_eq!(air.read(), Ok(Reading::number_list(&[19.5, 52.0])));
        assert_eq!(air.act(set(true)), Err(wrong_part("D18")));
        air.make_safe().unwrap();
        assert_eq!(board.told(), Vec::<String>::new());
    }
}
