//! A DHT11 temperature and humidity sensor, which sends its readings as pulses on one wire.

use serde::Deserialize;
use zonk_board::{Air, Board, HardwareError, Place, Sensor, SocketKind, Wire};
use zonk_engine::{
    Act, Change, ChangedBy, Field, Give, Pattern, Places, Reading, Scale, Shown, Slot, Span, Type,
};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, settings, wire, wrong_part};
use crate::error::Fault;

pub(crate) const DRIVER: Driver = Driver {
    kind: "dht",
    socket: SocketKind::Digital,
    readings: &[
        Field {
            name: "celsius",
            kind: Type::Number,
            shown: &[
                Shown {
                    change: None,
                    places: Places::Tenths,
                    unit: "°C",
                    label: None,
                },
                Shown {
                    change: Some(Change::Heat(Scale::Fahrenheit)),
                    places: Places::Tenths,
                    unit: "°F",
                    label: None,
                },
            ],
            // What a DHT11 measures.
            range: Some(Span {
                least: 0,
                most: 50,
                rearm: 1,
            }),
        },
        Field {
            name: "humidity",
            kind: Type::Number,
            shown: &[Shown {
                change: None,
                places: Places::Whole,
                unit: "%",
                label: Some("humidity"),
            }],
            range: Some(Span {
                least: 0,
                most: 100,
                rearm: 2,
            }),
        },
    ],
    commands: &[],
    actions: &[
        (
            "temperature",
            Pattern::Give(Give {
                field: 0,
                gives: Type::Number,
                changed_by: Some(ChangedBy::Scale),
                places: Places::Tenths,
            }),
            &[Slot::Socket, Slot::Scale],
        ),
        (
            "humidity",
            Pattern::Give(Give {
                field: 1,
                gives: Type::Number,
                changed_by: None,
                places: Places::Whole,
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
struct Climate {
    wire: Wire,
}

fn read(name: &str, table: toml::Table) -> Result<Box<dyn Signal>, Fault> {
    let file: File = settings(name, table)?;
    Ok(Box::new(Climate {
        wire: wire(name, file.pin)?,
    }))
}

impl Signal for Climate {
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
            sensor: board.climate(place)?,
            socket,
        }))
    }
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
