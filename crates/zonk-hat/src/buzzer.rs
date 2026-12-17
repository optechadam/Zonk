//! A buzzer played by switching its pin from a thread of its own.

use std::{
    hint::spin_loop,
    sync::mpsc::{Receiver, Sender, TryRecvError, channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use zonk_errors::ZonkError;

use crate::{gpio::Gpio, socket::Socket};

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

enum Command {
    Start(f64),
    Stop(Sender<Result<(), ZonkError>>),
}

/// A passive buzzer. Silent when dropped.
#[derive(Debug)]
pub struct Buzzer {
    socket: String,
    commands: Option<Sender<Command>>,
    thread: Option<JoinHandle<()>>,
}

impl Buzzer {
    /// A silent buzzer on the socket's first wire.
    pub fn new(gpio: &Gpio, socket: Socket) -> Result<Self, ZonkError> {
        Self::with_pin(socket, gpio.output(socket)?)
    }

    fn with_pin(socket: Socket, pin: impl Pin) -> Result<Self, ZonkError> {
        let (commands, inbox) = channel();
        let thread = thread::Builder::new()
            .name(format!("buzzer-{socket}"))
            .spawn(move || play(pin, &inbox))
            .map_err(|error| ZonkError::PinFailed {
                socket: socket.to_string(),
                detail: error.to_string(),
            })?;
        Ok(Self {
            socket: socket.to_string(),
            commands: Some(commands),
            thread: Some(thread),
        })
    }

    /// Starts a tone, replacing the last one. Moved into the range 20 to 5,000 Hz.
    pub fn start(&self, hz: f64) -> Result<(), ZonkError> {
        self.send(Command::Start(hz))
    }

    /// Stops the tone and waits until the pin is confirmed off.
    pub fn stop(&self) -> Result<(), ZonkError> {
        let (confirm, confirmed) = channel();
        self.send(Command::Stop(confirm))?;
        confirmed
            .recv_timeout(STOP_LIMIT)
            .unwrap_or_else(|_late| Err(self.not_safe()))
    }

    fn send(&self, command: Command) -> Result<(), ZonkError> {
        let commands = self.commands.as_ref().ok_or_else(|| self.not_safe())?;
        commands.send(command).map_err(|_gone| self.not_safe())
    }

    fn not_safe(&self) -> ZonkError {
        ZonkError::OutputNotSafe {
            socket: self.socket.clone(),
        }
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
fn play(mut pin: impl Pin, inbox: &Receiver<Command>) {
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
                half_wave = Some(half_wave_of(hz));
                due = Instant::now();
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
            if pin.set(level).is_err() {
                half_wave = None;
            }
            due = next_due(due, half, Instant::now());
            wait_until(due);
        }
    }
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
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Clone, Default)]
    struct Recorder(Arc<Mutex<Vec<bool>>>);

    impl Pin for Recorder {
        fn set(&mut self, on: bool) -> Result<(), ZonkError> {
            self.0.lock().unwrap().push(on);
            Ok(())
        }
    }

    #[test]
    fn a_tone_switches_the_pin_and_stop_leaves_it_off() {
        let pin = Recorder::default();
        let buzzer = Buzzer::with_pin(Socket::D5, pin.clone()).unwrap();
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
        let buzzer = Buzzer::with_pin(Socket::D5, pin.clone()).unwrap();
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
