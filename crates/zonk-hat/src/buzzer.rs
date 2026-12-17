//! A buzzer played by switching its pin from a thread of its own.

use std::{
    hint::spin_loop,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, Sender, TryRecvError, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use zonk_board::Tone;
use zonk_errors::ZonkError;

use crate::socket::Socket;

const LOWEST_HZ: f64 = 20.0;
const HIGHEST_HZ: f64 = 5_000.0;
/// Sleeping can overshoot by about this much, so the last part of each wait is spent spinning.
const SPIN: Duration = Duration::from_micros(80);
const STOP_LIMIT: Duration = Duration::from_millis(100);

/// Something that can be switched on and off.
pub(crate) trait Pin: Send + 'static {
    /// Switches the pin.
    fn set(&mut self, on: bool) -> Result<(), ZonkError>;
}

type Failed = Arc<Mutex<Option<ZonkError>>>;

enum Command {
    Start(f64),
    Quiet,
    Stop(Sender<Result<(), ZonkError>>),
}

/// A passive buzzer. Silent when dropped.
#[derive(Debug)]
pub(crate) struct Buzzer {
    socket: String,
    /// What went wrong since the last command.
    failed: Failed,
    commands: Option<Sender<Command>>,
    thread: Option<JoinHandle<()>>,
}

impl Buzzer {
    /// A silent buzzer.
    pub(crate) fn new(socket: Socket, pin: impl Pin) -> Result<Self, ZonkError> {
        let (commands, inbox) = channel();
        let failed = Failed::default();
        let failures = Arc::clone(&failed);
        let thread = thread::Builder::new()
            .name(format!("buzzer-{socket}"))
            .spawn(move || play(pin, &inbox, &failures))
            .map_err(|error| ZonkError::PinFailed {
                socket: socket.to_string(),
                detail: error.to_string(),
            })?;
        Ok(Self {
            socket: socket.to_string(),
            failed,
            commands: Some(commands),
            thread: Some(thread),
        })
    }

    fn send(&self, command: Command) -> Result<(), ZonkError> {
        let commands = self.commands.as_ref().ok_or_else(|| self.not_safe())?;
        commands.send(command).map_err(|_gone| self.not_safe())
    }

    /// What went wrong with the pin since the last command, if anything did.
    fn last_failure(&self) -> Result<(), ZonkError> {
        lock(&self.failed).take().map_or(Ok(()), Err)
    }

    fn not_safe(&self) -> ZonkError {
        ZonkError::OutputNotSafe {
            socket: self.socket.clone(),
        }
    }
}

impl Tone for Buzzer {
    /// Moves the tone into the range 20 to 5,000 Hz.
    fn start(&mut self, hz: f64) -> Result<(), ZonkError> {
        self.last_failure()?;
        self.send(Command::Start(hz))
    }

    fn quiet(&mut self) -> Result<(), ZonkError> {
        // Asks for silence even after a failure, in case the pin works again.
        self.send(Command::Quiet)?;
        self.last_failure()
    }

    fn stop(&mut self) -> Result<(), ZonkError> {
        let (confirm, confirmed) = channel();
        self.send(Command::Stop(confirm))?;
        confirmed
            .recv_timeout(STOP_LIMIT)
            .unwrap_or_else(|_late| Err(self.not_safe()))
    }
}

impl Drop for Buzzer {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

/// The buzzer's thread. It alone touches the pin, and leaves it off when it ends.
fn play(mut pin: impl Pin, inbox: &Receiver<Command>, failed: &Failed) {
    let mut half_wave = None;
    let mut due = Instant::now();
    let mut level = false;
    loop {
        let command = if half_wave.is_some() {
            inbox.try_recv()
        } else {
            inbox.recv().map_err(|_gone| TryRecvError::Disconnected)
        };
        match command {
            Ok(Command::Start(hz)) => {
                if half_wave.is_none() {
                    due = Instant::now();
                }
                half_wave = Some(half_wave_of(hz));
                // Commands can come faster than waves, so take them all before the next wave.
                continue;
            }
            Ok(Command::Quiet) => {
                (half_wave, level) = (None, false);
                if let Err(error) = pin.set(false) {
                    *lock(failed) = Some(error);
                }
            }
            Ok(Command::Stop(confirm)) => {
                (half_wave, level) = (None, false);
                if confirm.send(pin.set(false)).is_err() {
                    continue;
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                drop(pin.set(false));
                return;
            }
        }
        if let Some(half) = half_wave {
            level = !level;
            if let Err(error) = pin.set(level) {
                *lock(failed) = Some(error);
                half_wave = None;
            }
            due = next_due(due, half, Instant::now());
            wait_until(due);
        }
    }
}

fn lock(failed: &Failed) -> std::sync::MutexGuard<'_, Option<ZonkError>> {
    failed.lock().unwrap_or_else(PoisonError::into_inner)
}

fn half_wave_of(hz: f64) -> Duration {
    let hz = if hz.is_nan() {
        LOWEST_HZ
    } else {
        hz.clamp(LOWEST_HZ, HIGHEST_HZ)
    };
    Duration::from_secs_f64(0.5 / hz)
}

/// Counts from the last due time so the pitch doesn't drift, or from now after falling behind.
fn next_due(due: Instant, half: Duration, now: Instant) -> Instant {
    let next = due + half;
    if next < now { now + half } else { next }
}

fn wait_until(due: Instant) {
    loop {
        let left = due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        if left > SPIN {
            thread::sleep(left.saturating_sub(SPIN));
        } else {
            spin_loop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Recorder(Arc<Mutex<Vec<bool>>>);

    impl Pin for Recorder {
        fn set(&mut self, on: bool) -> Result<(), ZonkError> {
            self.0.lock().unwrap().push(on);
            Ok(())
        }
    }

    /// A pin that can't be changed.
    struct Stuck;

    impl Pin for Stuck {
        fn set(&mut self, _: bool) -> Result<(), ZonkError> {
            let (socket, detail) = ("D5".into(), "stuck".into());
            Err(ZonkError::PinFailed { socket, detail })
        }
    }

    #[test]
    fn quiet_ends_the_tone_without_waiting() {
        let pin = Recorder::default();
        let mut buzzer = Buzzer::new(Socket::D5, pin.clone()).unwrap();
        buzzer.start(1_000.0).unwrap();
        thread::sleep(Duration::from_millis(5));
        buzzer.quiet().unwrap();
        buzzer.stop().unwrap();
        let levels = pin.0.lock().unwrap().clone();
        assert!(levels.contains(&true));
        assert!(
            levels.ends_with(&[false, false]),
            "once for quiet and once for stop"
        );
    }

    #[test]
    fn a_flood_of_tones_can_still_be_stopped() {
        let pin = Recorder::default();
        let mut buzzer = Buzzer::new(Socket::D5, pin.clone()).unwrap();
        for hz in 0..4_000 {
            buzzer.start(400.0 + f64::from(hz % 100)).unwrap();
        }
        assert_eq!(buzzer.stop(), Ok(()));
        let length = pin.0.lock().unwrap().len();
        let asked = Instant::now();
        drop(buzzer);
        assert!(asked.elapsed() < STOP_LIMIT);
        assert_eq!(
            pin.0.lock().unwrap().len(),
            length + 1,
            "only the last one, to be sure"
        );
    }

    #[test]
    fn a_stuck_pin_is_reported_once_by_the_next_command() {
        let mut buzzer = Buzzer::new(Socket::D5, Stuck).unwrap();
        let wait = || thread::sleep(Duration::from_millis(20));
        let is_stuck = |result| matches!(result, Err(ZonkError::PinFailed { .. }));
        buzzer.start(1_000.0).unwrap();
        wait();
        assert!(is_stuck(buzzer.start(500.0)));
        assert_eq!(buzzer.start(500.0), Ok(()));
        wait();
        assert!(is_stuck(buzzer.quiet()));
    }

    #[test]
    fn stopping_a_stuck_pin_is_an_error() {
        let mut buzzer = Buzzer::new(Socket::D5, Stuck).unwrap();
        buzzer.start(1_000.0).unwrap();
        assert!(matches!(buzzer.stop(), Err(ZonkError::PinFailed { .. })));
    }

    #[test]
    fn a_tone_switches_the_pin_and_stop_leaves_it_off() {
        let pin = Recorder::default();
        let mut buzzer = Buzzer::new(Socket::D5, pin.clone()).unwrap();
        buzzer.start(1_000.0).unwrap();
        thread::sleep(Duration::from_millis(20));
        buzzer.stop().unwrap();
        let after_stop = pin.0.lock().unwrap().clone();
        assert!(after_stop.contains(&true));
        assert_eq!(after_stop.last(), Some(&false));
        thread::sleep(Duration::from_millis(5));
        assert_eq!(pin.0.lock().unwrap().len(), after_stop.len());
    }

    #[test]
    fn dropping_a_sounding_buzzer_leaves_the_pin_off() {
        let pin = Recorder::default();
        let mut buzzer = Buzzer::new(Socket::D5, pin.clone()).unwrap();
        buzzer.start(440.0).unwrap();
        thread::sleep(Duration::from_millis(5));
        drop(buzzer);
        assert_eq!(pin.0.lock().unwrap().last(), Some(&false));
    }

    #[test]
    fn extreme_tones_are_moved_into_range() {
        assert_eq!(half_wave_of(1e9), Duration::from_micros(100));
        for slow in [0.0, -5.0, f64::NAN] {
            assert_eq!(half_wave_of(slow), Duration::from_millis(25));
        }
    }

    #[test]
    fn a_late_wave_counts_from_now() {
        let (start, half) = (Instant::now(), Duration::from_millis(1));
        assert_eq!(next_due(start, half, start), start + half);
        let late = start + Duration::from_millis(50);
        assert_eq!(next_due(start, half, late), late + half);
    }
}
