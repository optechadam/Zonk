//! Distance sensors that measure in the background. One thread pings them in turn, so they never
//! hear each other's echoes.

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use zonk_board::Distance;
use zonk_errors::ZonkError;

use crate::ranger::{DistanceFilter, Ranger};

/// Echoes need this long to fade before the next ping.
const BETWEEN_PINGS: Duration = Duration::from_millis(60);
const REMOVE_LIMIT: Duration = Duration::from_millis(500);

type Latest = Arc<Mutex<Result<Option<f64>, ZonkError>>>;

enum Command {
    Add(Box<Ranger>, Latest),
    /// Gives a sensor's pin back, then confirms.
    Remove(Latest, Sender<()>),
}

/// The sensors in use. The thread starts with the first one, and ends with this.
#[derive(Debug, Default)]
pub(crate) struct Rangers(Mutex<Option<Sender<Command>>>);

impl Rangers {
    /// Starts measuring with a sensor.
    pub(crate) fn add(&self, ranger: Ranger) -> Result<Measuring, ZonkError> {
        let socket = ranger.socket().to_string();
        let failed = |detail: String| ZonkError::PinFailed {
            socket: socket.clone(),
            detail,
        };
        let mut sender = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let commands = match sender.as_ref() {
            Some(commands) => commands.clone(),
            None => {
                let (commands, inbox) = channel();
                thread::Builder::new()
                    .name("rangers".into())
                    .spawn(move || measure(&inbox))
                    .map_err(|error| failed(error.to_string()))?;
                sender.insert(commands).clone()
            }
        };
        let latest = Latest::new(Mutex::new(Ok(None)));
        commands
            .send(Command::Add(Box::new(ranger), Arc::clone(&latest)))
            .map_err(|error| failed(error.to_string()))?;
        Ok(Measuring { latest, commands })
    }
}

/// One sensor that is measuring. Its socket is free once this is dropped.
#[derive(Debug)]
pub(crate) struct Measuring {
    latest: Latest,
    commands: Sender<Command>,
}

impl Distance for Measuring {
    fn latest(&mut self) -> Result<Option<f64>, ZonkError> {
        lock(&self.latest).clone()
    }
}

impl Drop for Measuring {
    fn drop(&mut self) {
        let (confirm, confirmed) = channel();
        let remove = Command::Remove(Arc::clone(&self.latest), confirm);
        if self.commands.send(remove).is_ok() {
            // Too late only means the socket is busy a little longer, and taking it says so.
            confirmed.recv_timeout(REMOVE_LIMIT).unwrap_or_default();
        }
    }
}

fn lock(latest: &Latest) -> MutexGuard<'_, Result<Option<f64>, ZonkError>> {
    latest.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The thread: pings each sensor in turn until everyone who could add one is gone.
fn measure(inbox: &Receiver<Command>) {
    let mut sensors: Vec<(Box<Ranger>, DistanceFilter, Latest)> = Vec::new();
    let mut turn = 0;
    let mut next_ping = Instant::now();
    loop {
        let command = if sensors.is_empty() {
            inbox.recv().map_err(|_gone| RecvTimeoutError::Disconnected)
        } else {
            inbox.recv_timeout(next_ping.saturating_duration_since(Instant::now()))
        };
        match command {
            Ok(Command::Add(ranger, latest)) => {
                let filter = DistanceFilter::new(ranger.socket());
                sensors.push((ranger, filter, latest));
            }
            Ok(Command::Remove(latest, confirm)) => {
                sensors.retain(|(_, _, other)| !Arc::ptr_eq(other, &latest));
                // Nobody listening means the sensor was dropped without waiting.
                confirm.send(()).unwrap_or_default();
            }
            Err(RecvTimeoutError::Timeout) => {
                if turn >= sensors.len() {
                    turn = 0;
                }
                if let Some((ranger, filter, latest)) = sensors.get_mut(turn) {
                    next_ping = Instant::now() + BETWEEN_PINGS;
                    let reading = ranger.ping().and_then(|echo| filter.add(echo));
                    *lock(latest) = reading;
                }
                turn = turn.saturating_add(1);
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use zonk_board::Wire;

    use super::*;
    use crate::{
        gpio::{Gpio, Setup},
        testing::{FakePins, place},
    };

    fn ranger(pins: &FakePins, socket: &str) -> Result<Ranger, ZonkError> {
        let gpio = Gpio::new(pins.clone());
        Ok(Ranger::new(
            gpio.open(&place(socket, Wire::First), Setup::Output)?,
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
