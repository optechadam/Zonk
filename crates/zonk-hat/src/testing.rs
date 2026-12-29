//! Pretend pins for this crate's tests. They remember how they were used.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt::Debug,
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

use crate::{
    gpio::{Edge, Line, PinFault, Pins, Setup},
    servo::{PwmFault, PwmLine, Pwms},
    socket::Pin,
};

/// Looks at a sensor's latest reading over and over until it is one that is wanted, for up to
/// five seconds. Sensors read on their own threads, so a reading comes when it comes.
pub fn wait_for<T: Debug>(mut latest: impl FnMut() -> T, wanted: impl Fn(&T) -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let seen = latest();
        if wanted(&seen) {
            return;
        }
        assert!(Instant::now() < end, "still {seen:?}");
        thread::sleep(Duration::from_millis(2));
    }
}

/// The pins. Copies share the same ones.
#[derive(Debug, Clone, Default)]
pub struct FakePins(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    log: Vec<String>,
    taken: BTreeSet<Pin>,
    outputs: BTreeSet<Pin>,
    levels: BTreeMap<Pin, bool>,
    failing: bool,
    edges: VecDeque<Option<Edge>>,
    /// Given for every edge that isn't in `edges`.
    echo_micros: Option<u64>,
    clock_ns: u64,
    rising_next: bool,
    /// How many edges have been given out, to number the next one.
    counted: u32,
}

impl FakePins {
    /// How pins were set up, such as `16 Output`.
    pub fn log(&self) -> Vec<String> {
        self.state().log.clone()
    }

    pub fn fail(&self) {
        self.state().failing = true;
    }

    pub fn level(&self, pin: u32) -> bool {
        let pin = Pin::new(pin);
        self.state().levels.get(&pin).copied().unwrap_or(false)
    }

    pub fn set_level(&self, pin: u32, on: bool) {
        self.state().levels.insert(Pin::new(pin), on);
    }

    pub fn leave_as_output(&self, pin: u32) {
        self.state().outputs.insert(Pin::new(pin));
    }

    /// The next edges, as rising and microseconds, numbered in turn. `None` is a wait that ends
    /// without one.
    pub fn give_edges(&self, edges: &[Option<(bool, u64)>]) {
        let mut state = self.state();
        for edge in edges {
            let edge = edge.map(|(rising, micros)| {
                state.counted += 1;
                Edge {
                    rising,
                    at_ns: micros * 1_000,
                    number: state.counted,
                }
            });
            state.edges.push_back(edge);
        }
    }

    /// The next edges just as they are, with their own numbers, then a wait that ends without one.
    pub fn give_heard(&self, edges: &[Edge]) {
        let mut state = self.state();
        state.edges.extend(edges.iter().copied().map(Some));
        state.edges.push_back(None);
    }

    /// Answers every later ping with an echo this long, or not at all.
    pub fn echo(&self, micros: Option<u64>) {
        self.state().echo_micros = micros;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }
}

impl Pins for FakePins {
    fn open(&self, pin: Pin, setup: Setup) -> Result<Box<dyn Line>, PinFault> {
        let mut state = self.state();
        if !state.taken.insert(pin) {
            return Err(PinFault::Busy);
        }
        state.log.push(format!("{pin} {setup:?}"));
        let pins = self.clone();
        Ok(Box::new(FakeLine { pins, pin }))
    }

    fn is_output(&self, pin: Pin) -> Result<bool, PinFault> {
        Ok(self.state().outputs.contains(&pin))
    }
}

#[derive(Debug)]
struct FakeLine {
    pins: FakePins,
    pin: Pin,
}

impl FakeLine {
    fn working(&self) -> Result<MutexGuard<'_, State>, PinFault> {
        let state = self.pins.state();
        if state.failing {
            Err(PinFault::Other("unplugged".into()))
        } else {
            Ok(state)
        }
    }
}

impl Line for FakeLine {
    fn set(&self, on: bool) -> Result<(), PinFault> {
        self.working()?.levels.insert(self.pin, on);
        Ok(())
    }

    fn is_on(&self) -> Result<bool, PinFault> {
        let state = self.working()?;
        Ok(state.levels.get(&self.pin).copied().unwrap_or(false))
    }

    fn change(&self, setup: Setup) -> Result<(), PinFault> {
        let mut state = self.working()?;
        state.log.push(format!("{} {setup:?}", self.pin));
        Ok(())
    }

    fn next_edge(&self, limit: Duration) -> Result<Option<Edge>, PinFault> {
        let mut state = self.working()?;
        if limit.is_zero() {
            return Ok(None);
        }
        if let Some(edge) = state.edges.pop_front() {
            return Ok(edge);
        }
        let Some(micros) = state.echo_micros else {
            return Ok(None);
        };
        state.rising_next = !state.rising_next;
        state.clock_ns += micros * 1_000;
        state.counted += 1;
        Ok(Some(Edge {
            rising: state.rising_next,
            at_ns: state.clock_ns,
            number: state.counted,
        }))
    }
}

impl Drop for FakeLine {
    fn drop(&mut self) {
        self.pins.state().taken.remove(&self.pin);
    }
}

/// A pretend PWM. Copies share the same one.
#[derive(Debug, Clone, Default)]
pub struct FakePwms(Arc<Mutex<PwmState>>);

#[derive(Debug, Default)]
struct PwmState {
    log: Vec<String>,
    off: bool,
    failing: bool,
}

impl FakePwms {
    /// What was asked of it, such as `20000 1500`: a pulse of 1500 µs every 20000 µs.
    pub fn log(&self) -> Vec<String> {
        self.state().log.clone()
    }

    /// As if the Pi hadn't restarted since Zonk was installed.
    pub fn turn_off(&self) {
        self.state().off = true;
    }

    pub fn turn_on(&self) {
        self.state().off = false;
    }

    pub fn fail(&self) {
        self.state().failing = true;
    }

    /// As if the PWM answered again after [`FakePwms::fail`].
    pub fn mend(&self) {
        self.state().failing = false;
    }

    fn state(&self) -> MutexGuard<'_, PwmState> {
        self.0.lock().unwrap()
    }
}

impl Pwms for FakePwms {
    fn open(&self, channel: u32) -> Result<Box<dyn PwmLine>, PwmFault> {
        let mut state = self.state();
        if state.off {
            return Err(PwmFault("no PWM".into()));
        }
        state.log.push(format!("open {channel}"));
        Ok(Box::new(FakePwmLine(self.clone())))
    }
}

#[derive(Debug)]
struct FakePwmLine(FakePwms);

impl FakePwmLine {
    fn tell(&self, what: String) -> Result<(), PwmFault> {
        let mut state = self.0.state();
        if state.failing {
            return Err(PwmFault("unplugged".into()));
        }
        state.log.push(what);
        Ok(())
    }
}

impl PwmLine for FakePwmLine {
    fn pulse(&mut self, period: Duration, high: Duration) -> Result<(), PwmFault> {
        self.tell(format!("{} {}", period.as_micros(), high.as_micros()))
    }

    fn stop(&mut self) -> Result<(), PwmFault> {
        self.tell("stop".into())
    }
}

impl Drop for FakePwmLine {
    fn drop(&mut self) {
        self.0.state().log.push("closed".into());
    }
}
