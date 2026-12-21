//! Analog sensors, read in the background. The HAT's analog chip answers on the I2C bus, so one
//! thread asks it about each sensor in turn and keeps the newest level of each.

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
    time::Duration,
};

use zonk_board::{Analog, Place, Wire};
use zonk_errors::ZonkError;
use zonk_util::sync::lock;

use crate::{
    background::{Background, Polling, Sensor, Turns},
    bus::{AnalogSocket, Bus},
};

/// How often each sensor is read. Fast enough for a clap, slow enough to leave the bus free.
const EVERY: Duration = Duration::from_millis(20);

/// One channel of the analog chip.
pub(crate) struct Channel {
    bus: Arc<Mutex<Bus>>,
    channel: u8,
    socket: String,
}

impl Sensor for Channel {
    type Value = f64;

    fn read(&mut self) -> Result<Option<f64>, ZonkError> {
        lock(&self.bus).channel_level(self.channel).map(Some)
    }

    fn socket(&self) -> String {
        self.socket.clone()
    }
}

/// The analog sensors in use.
#[derive(Debug)]
pub(crate) struct Levels {
    bus: Arc<Mutex<Bus>>,
    background: Background<Channel>,
    taken: Arc<Mutex<BTreeSet<Place>>>,
}

impl Levels {
    pub(crate) fn new(bus: Arc<Mutex<Bus>>) -> Self {
        Self {
            bus,
            background: Background::new("levels", Turns::AllEvery(EVERY)),
            taken: Arc::default(),
        }
    }

    /// Starts reading the sensor in a place. `UnknownSocket` if it isn't an analog socket, and
    /// `SocketBusy` if something else is reading it.
    pub(crate) fn add(&self, place: &Place) -> Result<Reading, ZonkError> {
        let socket: AnalogSocket = place.socket.parse()?;
        let channel = match place.wire {
            Wire::First => socket.channel(),
            Wire::Second => socket.channel().saturating_add(1),
        };
        if !lock(&self.taken).insert(place.clone()) {
            let socket = place.socket.clone();
            return Err(ZonkError::SocketBusy { socket });
        }
        let sensor = Channel {
            bus: Arc::clone(&self.bus),
            channel,
            socket: place.socket.clone(),
        };
        let polling = self.background.add(sensor).map_err(|error| {
            lock(&self.taken).remove(place);
            ZonkError::BusUnavailable {
                detail: error.to_string(),
            }
        })?;
        Ok(Reading {
            polling: Some(polling),
            taken: Arc::clone(&self.taken),
            place: place.clone(),
        })
    }
}

/// One sensor being read. Its socket is free once this is dropped.
#[derive(Debug)]
pub(crate) struct Reading {
    /// `None` only while being dropped.
    polling: Option<Polling<Channel>>,
    taken: Arc<Mutex<BTreeSet<Place>>>,
    place: Place,
}

impl Analog for Reading {
    fn latest(&mut self) -> Result<Option<f64>, ZonkError> {
        self.polling.as_ref().map_or(Ok(None), Polling::latest)
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        // The thread lets go of the sensor first, so the socket is free only once it has.
        drop(self.polling.take());
        lock(&self.taken).remove(&self.place);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        thread,
        time::{Duration, Instant},
    };

    use super::*;
    use crate::bus::testing::FakeBus;

    fn place(socket: &str, wire: Wire) -> Place {
        let socket = socket.into();
        Place { socket, wire }
    }

    fn wait_for(sensor: &mut Reading, wanted: Result<Option<f64>, ZonkError>) {
        let until = Instant::now() + Duration::from_secs(2);
        while sensor.latest() != wanted {
            assert!(Instant::now() < until, "still {:?}", sensor.latest());
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn each_sensor_reads_its_own_channel_over_and_over() {
        let fake = FakeBus::default();
        let levels = Levels::new(Arc::new(Mutex::new(fake.bus())));
        fake.set(0, 4_095);
        fake.set(5, 0);
        let mut first = levels.add(&place("A0", Wire::First)).unwrap();
        let mut second = levels.add(&place("A4", Wire::Second)).unwrap();
        wait_for(&mut first, Ok(Some(100.0)));
        wait_for(&mut second, Ok(Some(0.0)));
        fake.set(5, 2_048);
        let half = 2_048.0 / 4_095.0 * 100.0;
        wait_for(&mut second, Ok(Some(half)));
    }

    #[test]
    fn a_socket_is_read_by_one_sensor_until_it_is_dropped() {
        let fake = FakeBus::default();
        let levels = Levels::new(Arc::new(Mutex::new(fake.bus())));
        let first = levels.add(&place("A2", Wire::First)).unwrap();
        let busy = levels.add(&place("A2", Wire::First)).err();
        assert_eq!(
            busy,
            Some(ZonkError::SocketBusy {
                socket: "A2".into()
            })
        );
        assert!(levels.add(&place("A2", Wire::Second)).is_ok());
        drop(first);
        assert!(levels.add(&place("A2", Wire::First)).is_ok());
    }

    #[test]
    fn a_digital_socket_is_not_analog() {
        let levels = Levels::new(Arc::new(Mutex::new(FakeBus::default().bus())));
        let wrong = levels.add(&place("D5", Wire::First)).err();
        assert_eq!(wrong, Some(ZonkError::UnknownSocket { name: "D5".into() }));
    }

    #[test]
    fn a_chip_that_stops_answering_is_an_error_until_it_answers() {
        let fake = FakeBus::default();
        let levels = Levels::new(Arc::new(Mutex::new(fake.bus())));
        fake.set(6, 4_095);
        let mut sensor = levels.add(&place("A6", Wire::First)).unwrap();
        wait_for(&mut sensor, Ok(Some(100.0)));
        fake.silence(true);
        let gone = ZonkError::BusUnavailable {
            detail: "the analog chip doesn't answer".into(),
        };
        wait_for(&mut sensor, Err(gone));
        fake.silence(false);
        wait_for(&mut sensor, Ok(Some(100.0)));
    }
}
