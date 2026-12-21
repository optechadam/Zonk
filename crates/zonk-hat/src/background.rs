//! Sensors read in the background. One thread reads every sensor of a kind in turn and keeps the
//! newest reading of each, so a block never waits for a sensor and sensors that would disturb
//! each other are never read at once.

use std::{
    fmt, io,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, SendError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use zonk_errors::ZonkError;
use zonk_util::sync::lock;

/// How long dropping a sensor waits for the thread to let go of it.
const REMOVE_LIMIT: Duration = Duration::from_millis(500);

/// The newest reading: `None` until the first one.
type Latest<T> = Arc<Mutex<Result<Option<T>, ZonkError>>>;

/// A sensor the thread reads.
pub(crate) trait Sensor: Send + 'static {
    type Value: Clone + Send + 'static;

    /// Reads once. The other sensors wait meanwhile, so this must be quick.
    fn read(&mut self) -> Result<Option<Self::Value>, ZonkError>;

    /// The socket it is plugged into, for errors.
    fn socket(&self) -> String;
}

/// How the thread takes turns.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Turns {
    /// One sensor, then a wait this long before the next, as distance sensors would hear each
    /// other's echoes.
    OneEvery(Duration),
    /// Every sensor, then a wait this long.
    AllEvery(Duration),
}

enum Command<S: Sensor> {
    Add(S, Latest<S::Value>),
    /// Lets go of a sensor, then confirms.
    Remove(Latest<S::Value>, Sender<()>),
}

/// The thread for one kind of sensor. It starts with the first sensor, starts again if it died,
/// and ends once this and every sensor are dropped.
pub(crate) struct Background<S: Sensor> {
    name: &'static str,
    turns: Turns,
    commands: Mutex<Option<Sender<Command<S>>>>,
}

impl<S: Sensor> fmt::Debug for Background<S> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Background")
            .field("name", &self.name)
            .finish()
    }
}

impl<S: Sensor> Background<S> {
    pub(crate) const fn new(name: &'static str, turns: Turns) -> Self {
        Self {
            name,
            turns,
            commands: Mutex::new(None),
        }
    }

    /// Starts reading a sensor.
    ///
    /// # Errors
    ///
    /// The system's error if the thread couldn't start.
    pub(crate) fn add(&self, sensor: S) -> io::Result<Polling<S>> {
        let latest = Latest::new(Mutex::new(Ok(None)));
        let mut command = Command::Add(sensor, Arc::clone(&latest));
        let mut commands = lock(&self.commands);
        // A thread that died can't take the sensor, which comes back to start a new one.
        if let Some(sender) = commands.as_ref() {
            match sender.send(command) {
                Ok(()) => {
                    let commands = sender.clone();
                    return Ok(Polling { latest, commands });
                }
                Err(SendError(back)) => {
                    tracing::warn!(
                        thread = self.name,
                        "a reading thread stopped, so it starts again"
                    );
                    command = back;
                }
            }
        }
        let (sender, inbox) = channel();
        let turns = self.turns;
        thread::Builder::new()
            .name(self.name.into())
            .spawn(move || read_in_turn(&inbox, turns))?;
        // The thread holds the inbox until it ends, and it ends only once every sender is gone.
        sender.send(command).unwrap_or_default();
        let commands = commands.insert(sender).clone();
        Ok(Polling { latest, commands })
    }
}

/// One sensor being read. The thread lets go of it once this is dropped.
pub(crate) struct Polling<S: Sensor> {
    latest: Latest<S::Value>,
    commands: Sender<Command<S>>,
}

impl<S: Sensor> fmt::Debug for Polling<S> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Polling").finish_non_exhaustive()
    }
}

impl<S: Sensor> Polling<S> {
    /// The newest reading, `None` until the first one, or why there is none.
    pub(crate) fn latest(&self) -> Result<Option<S::Value>, ZonkError> {
        lock(&self.latest).clone()
    }
}

impl<S: Sensor> Drop for Polling<S> {
    fn drop(&mut self) {
        let (confirm, confirmed) = channel();
        let remove = Command::Remove(Arc::clone(&self.latest), confirm);
        if self.commands.send(remove).is_ok() {
            // Too late only means the socket is busy a little longer, and taking it says so.
            confirmed.recv_timeout(REMOVE_LIMIT).unwrap_or_default();
        }
    }
}

/// The sensors a thread reads. If the thread dies, each says so rather than keep an old reading.
struct Reading<S: Sensor>(Vec<(S, Latest<S::Value>)>);

impl<S: Sensor> Drop for Reading<S> {
    fn drop(&mut self) {
        if thread::panicking() {
            for (sensor, latest) in &self.0 {
                *lock(latest) = Err(ZonkError::PinFailed {
                    socket: sensor.socket(),
                    detail: "the thread reading it stopped".into(),
                });
            }
        }
    }
}

/// The thread: reads the sensors in turn until everyone who could add one is gone.
fn read_in_turn<S: Sensor>(inbox: &Receiver<Command<S>>, turns: Turns) {
    let mut sensors = Reading(Vec::new());
    let mut turn = 0;
    let mut next = Instant::now();
    loop {
        let command = if sensors.0.is_empty() {
            inbox.recv().map_err(|_gone| RecvTimeoutError::Disconnected)
        } else {
            inbox.recv_timeout(next.saturating_duration_since(Instant::now()))
        };
        match command {
            Ok(Command::Add(sensor, latest)) => sensors.0.push((sensor, latest)),
            Ok(Command::Remove(latest, confirm)) => {
                sensors.0.retain(|(_, other)| !Arc::ptr_eq(other, &latest));
                // Nobody listening means the sensor was dropped without waiting.
                confirm.send(()).unwrap_or_default();
            }
            Err(RecvTimeoutError::Timeout) => match turns {
                Turns::OneEvery(gap) => {
                    if turn >= sensors.0.len() {
                        turn = 0;
                    }
                    if let Some((sensor, latest)) = sensors.0.get_mut(turn) {
                        next = Instant::now() + gap;
                        let reading = sensor.read();
                        *lock(latest) = reading;
                    }
                    turn = turn.saturating_add(1);
                }
                Turns::AllEvery(gap) => {
                    next = Instant::now() + gap;
                    for (sensor, latest) in &mut sensors.0 {
                        let reading = sensor.read();
                        *lock(latest) = reading;
                    }
                }
            },
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    use zonk_util::log::logged;

    use super::*;

    /// Counts its readings, and panics once when told to.
    struct Counter {
        socket: &'static str,
        count: u32,
        reads: Arc<AtomicU32>,
        panic: Arc<AtomicBool>,
    }

    impl Sensor for Counter {
        type Value = u32;

        fn read(&mut self) -> Result<Option<u32>, ZonkError> {
            assert!(
                !self.panic.swap(false, Ordering::SeqCst),
                "a sensor's read panicked, for a test"
            );
            self.count += 1;
            self.reads.fetch_add(1, Ordering::SeqCst);
            Ok(Some(self.count))
        }

        fn socket(&self) -> String {
            self.socket.into()
        }
    }

    fn counter(socket: &'static str) -> (Counter, Arc<AtomicU32>, Arc<AtomicBool>) {
        let (reads, panic) = (Arc::default(), Arc::default());
        let sensor = Counter {
            socket,
            count: 0,
            reads: Arc::clone(&reads),
            panic: Arc::clone(&panic),
        };
        (sensor, reads, panic)
    }

    fn wait_for<S: Sensor>(
        polling: &Polling<S>,
        wanted: impl Fn(&Result<Option<S::Value>, ZonkError>) -> bool,
    ) {
        let end = Instant::now() + Duration::from_secs(2);
        while !wanted(&polling.latest()) {
            assert!(Instant::now() < end, "still waiting");
            thread::sleep(Duration::from_millis(2));
        }
    }

    const QUICK: Duration = Duration::from_millis(2);

    #[test]
    fn every_sensor_is_read_over_and_over_in_either_way_of_taking_turns() {
        for turns in [Turns::OneEvery(QUICK), Turns::AllEvery(QUICK)] {
            let background = Background::new("test", turns);
            let (one, _, _) = counter("D22");
            let (two, _, _) = counter("D24");
            let one = background.add(one).unwrap();
            let two = background.add(two).unwrap();
            for polling in [&one, &two] {
                wait_for(polling, |latest| matches!(latest, Ok(Some(3..))));
            }
        }
    }

    #[test]
    fn a_dropped_sensor_is_read_no_more() {
        let background = Background::new("test", Turns::AllEvery(QUICK));
        let (sensor, reads, _) = counter("A0");
        let polling = background.add(sensor).unwrap();
        wait_for(&polling, |latest| matches!(latest, Ok(Some(1..))));
        drop(polling);
        let after = reads.load(Ordering::SeqCst);
        thread::sleep(Duration::from_millis(20));
        assert_eq!(reads.load(Ordering::SeqCst), after);
    }

    #[test]
    fn a_thread_that_died_says_so_and_starts_again_with_the_next_sensor() {
        let background = Background::new("test", Turns::AllEvery(QUICK));
        let (sensor, _, panic) = counter("A2");
        let first = background.add(sensor).unwrap();
        wait_for(&first, |latest| matches!(latest, Ok(Some(1..))));
        panic.store(true, Ordering::SeqCst);
        wait_for(&first, |latest| {
            *latest
                == Err(ZonkError::PinFailed {
                    socket: "A2".into(),
                    detail: "the thread reading it stopped".into(),
                })
        });
        let (sensor, _, _) = counter("A4");
        let (second, notes) = logged(|| background.add(sensor).unwrap());
        assert!(notes.contains("a reading thread stopped"), "{notes}");
        assert!(notes.contains("thread=\"test\""), "{notes}");
        wait_for(&second, |latest| matches!(latest, Ok(Some(2..))));
        let (sensor, _, _) = counter("A6");
        let (_third, notes) = logged(|| background.add(sensor).unwrap());
        assert_eq!(notes, "");
        // The first is gone with its thread, so dropping it doesn't wait.
        drop(first);
    }
}
