//! An ultrasonic distance sensor, which times an echo to measure centimeters.

use serde::Deserialize;
use zonk_board::{Board, HardwareError, Place, Sensor, SocketKind, Wire};
use zonk_engine::{Act, Action, Reading, Slot};
use zonk_errors::ZonkError;

use super::{Driver, Part, Signal, settings, wire, wrong_part};
use crate::error::Fault;

pub(crate) const DRIVER: Driver = Driver {
    kind: "pulse_echo",
    socket: SocketKind::Digital,
    actions: &[
        ("distance", Action::Distance, &[Slot::Socket, Slot::Unit]),
        (
            "closer_than",
            Action::CloserThan,
            &[Slot::Socket, Slot::Limit, Slot::Unit],
        ),
    ],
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
        Ok(latest.map_or(Reading::NotReady, Reading::Distance))
    }

    fn is_sensor(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;

    use super::*;
    use crate::drivers::testing::connect;

    #[test]
    fn it_is_not_ready_until_it_has_a_reading_and_can_be_told_nothing() {
        let board = MemoryBoard::new();
        let mut sensor = connect(&board, "D22", "type = \"pulse_echo\"\npin = 1");
        assert!(sensor.is_sensor());
        assert_eq!(sensor.read(), Ok(Reading::NotReady));
        board.set_distance("D22", Ok(Some(42.0)));
        assert_eq!(sensor.read(), Ok(Reading::Distance(42.0)));
        assert_eq!(sensor.act(Act::Light(true)), Err(wrong_part("D22")));
        sensor.make_safe().unwrap();
        assert_eq!(board.told(), Vec::<String>::new());
    }
}
