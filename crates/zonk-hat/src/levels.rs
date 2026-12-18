//! Analog sensors, read in the background. The HAT's analog chip answers on the I2C bus, so one
//! thread asks it about each sensor in turn and keeps the newest level of each.

use std::{
    collections::BTreeSet,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use zonk_board::{Analog, Place, Wire};
use zonk_errors::ZonkError;

use crate::bus::{AnalogSocket, Bus};

/// How often each sensor is read. Fast enough for a clap, slow enough to leave the bus free.
const EVERY: Duration = Duration::from_millis(20);
const REMOVE_LIMIT: Duration = Duration::from_millis(500);

type Latest = Arc<Mutex<Result<Option<f64>, ZonkError>>>;

enum Command {
    Add(u8, Latest),
    /// Stops reading a sensor, then confirms.
    Remove(Latest, Sender<()>),
}

/// The analog sensors in use. The thread starts with the first one, and ends with this.
#[derive(Debug)]
pub(crate) struct Levels {
    bus: Arc<Mutex<Bus>>,
    commands: Mutex<Option<Sender<Command>>>,
    taken: Arc<Mutex<BTreeSet<Place>>>,
}

impl Levels {
    pub(crate) fn new(bus: Arc<Mutex<Bus>>) -> Self {
        Self {
            bus,
            commands: Mutex::new(None),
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
        let started = self.start(channel);
        if started.is_err() {
            lock(&self.taken).remove(place);
        }
        let (commands, latest) = started?;
        Ok(Reading {
            latest,
            commands,
            taken: Arc::clone(&self.taken),
            place: place.clone(),
        })
    }

    fn start(&self, chip_channel: u8) -> Result<(Sender<Command>, Latest), ZonkError> {
        let failed = |detail: String| ZonkError::BusUnavailable { detail };
        let mut sender = lock(&self.commands);
        let commands = match sender.as_ref() {
            Some(commands) => commands.clone(),
            None => {
                let (commands, inbox) = channel();
                let bus = Arc::clone(&self.bus);
                thread::Builder::new()
                    .name("levels".into())
                    .spawn(move || read_all(&inbox, &bus))
                    .map_err(|error| failed(error.to_string()))?;
                sender.insert(commands).clone()
            }
        };
        let latest = Latest::new(Mutex::new(Ok(None)));
        commands
            .send(Command::Add(chip_channel, Arc::clone(&latest)))
            .map_err(|error| failed(error.to_string()))?;
        Ok((commands, latest))
    }
}

/// One sensor being read. Its socket is free once this is dropped.
#[derive(Debug)]
pub(crate) struct Reading {
    latest: Latest,
    commands: Sender<Command>,
    taken: Arc<Mutex<BTreeSet<Place>>>,
    place: Place,
}

impl Analog for Reading {
    fn latest(&mut self) -> Result<Option<f64>, ZonkError> {
        lock(&self.latest).clone()
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        let (confirm, confirmed) = channel();
        let remove = Command::Remove(Arc::clone(&self.latest), confirm);
        if self.commands.send(remove).is_ok() {
            // Too late only means one more reading nobody uses.
            confirmed.recv_timeout(REMOVE_LIMIT).unwrap_or_default();
        }
        lock(&self.taken).remove(&self.place);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The thread: reads every sensor, then waits, until everyone who could add one is gone.
fn read_all(inbox: &Receiver<Command>, bus: &Mutex<Bus>) {
    let mut sensors: Vec<(u8, Latest)> = Vec::new();
    let mut next = Instant::now();
    loop {
        let command = if sensors.is_empty() {
            inbox.recv().map_err(|_gone| RecvTimeoutError::Disconnected)
        } else {
            inbox.recv_timeout(next.saturating_duration_since(Instant::now()))
        };
        match command {
            Ok(Command::Add(channel, latest)) => {
                *lock(&latest) = lock(bus).channel_level(channel).map(Some);
                sensors.push((channel, latest));
            }
            Ok(Command::Remove(latest, confirm)) => {
                sensors.retain(|(_, other)| !Arc::ptr_eq(other, &latest));
                // Nobody listening means the sensor was dropped without waiting.
                confirm.send(()).unwrap_or_default();
            }
            Err(RecvTimeoutError::Timeout) => {
                next = Instant::now() + EVERY;
                let mut bus = lock(bus);
                for (channel, latest) in &sensors {
                    *lock(latest) = bus.channel_level(*channel).map(Some);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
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
