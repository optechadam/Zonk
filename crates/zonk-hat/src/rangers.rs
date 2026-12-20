//! Distance sensors that measure in the background. One thread pings them in turn, so they never
//! hear each other's echoes.

use std::time::Duration;

use zonk_board::Distance;
use zonk_errors::ZonkError;

use crate::{
    background::{Background, Polling, Sensor, Turns},
    ranger::{DistanceFilter, Ranger},
};

/// Echoes need this long to fade before the next ping.
const BETWEEN_PINGS: Duration = Duration::from_millis(60);

/// A sensor, and the echoes it heard lately.
pub(crate) struct Pinged {
    ranger: Ranger,
    filter: DistanceFilter,
}

impl Sensor for Pinged {
    type Value = f64;

    fn read(&mut self) -> Result<Option<f64>, ZonkError> {
        self.ranger.ping().and_then(|echo| self.filter.add(echo))
    }

    fn socket(&self) -> String {
        self.ranger.socket().to_string()
    }
}

/// The sensors in use.
#[derive(Debug)]
pub(crate) struct Rangers(Background<Pinged>);

impl Default for Rangers {
    fn default() -> Self {
        Self(Background::new("rangers", Turns::OneEvery(BETWEEN_PINGS)))
    }
}

impl Rangers {
    /// Starts measuring with a sensor.
    pub(crate) fn add(&self, ranger: Ranger) -> Result<Measuring, ZonkError> {
        let socket = ranger.socket().to_string();
        let filter = DistanceFilter::new(ranger.socket());
        let polling = self.0.add(Pinged { ranger, filter });
        let polling = polling.map_err(|error| ZonkError::PinFailed {
            socket,
            detail: error.to_string(),
        })?;
        Ok(Measuring(polling))
    }
}

/// One sensor that is measuring. Its socket is free once this is dropped.
#[derive(Debug)]
pub(crate) struct Measuring(Polling<Pinged>);

impl Distance for Measuring {
    fn latest(&mut self) -> Result<Option<f64>, ZonkError> {
        self.0.latest()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use zonk_board::{Place, Wire};

    use super::*;
    use crate::{
        gpio::{Gpio, Setup},
        testing::FakePins,
    };

    fn ranger(pins: &FakePins, socket: &str) -> Result<Ranger, ZonkError> {
        let gpio = Gpio::new(pins.clone());
        Ok(Ranger::new(
            gpio.open(&Place::new(socket, Wire::First), Setup::Output)?,
        ))
    }

    /// Waits for a reading like this, for up to two seconds.
    fn wait_for(sensor: &mut Measuring, wanted: impl Fn(&Result<Option<f64>, ZonkError>) -> bool) {
        let end = Instant::now() + Duration::from_secs(2);
        while !wanted(&sensor.latest()) {
            assert!(Instant::now() < end, "still {:?}", sensor.latest());
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn sensors_measure_by_themselves() {
        let pins = FakePins::default();
        pins.echo(Some(580));
        let rangers = Rangers::default();
        let mut one = rangers.add(ranger(&pins, "D22").unwrap()).unwrap();
        let mut two = rangers.add(ranger(&pins, "D24").unwrap()).unwrap();
        for sensor in [&mut one, &mut two] {
            wait_for(sensor, |latest| *latest == Ok(Some(10.0)));
        }
    }

    #[test]
    fn a_sensor_that_stops_answering_is_an_error_until_it_answers() {
        let pins = FakePins::default();
        let rangers = Rangers::default();
        let mut sensor = rangers.add(ranger(&pins, "D22").unwrap()).unwrap();
        wait_for(&mut sensor, |latest| {
            matches!(latest, Err(ZonkError::SensorNoEcho { .. }))
        });
        pins.echo(Some(1_160));
        wait_for(&mut sensor, |latest| *latest == Ok(Some(20.0)));
        pins.fail();
        wait_for(&mut sensor, |latest| {
            matches!(latest, Err(ZonkError::PinFailed { .. }))
        });
    }

    #[test]
    fn a_dropped_sensor_gives_its_socket_back_at_once() {
        let pins = FakePins::default();
        pins.echo(Some(580));
        let rangers = Rangers::default();
        let kept = rangers.add(ranger(&pins, "D24").unwrap()).unwrap();
        for _ in 0..3 {
            let sensor = rangers.add(ranger(&pins, "D22").unwrap()).unwrap();
            assert!(ranger(&pins, "D22").is_err());
            drop(sensor);
        }
        assert!(ranger(&pins, "D22").is_ok());
        drop(rangers);
        drop(kept);
        assert!(ranger(&pins, "D24").is_ok());
    }
}
